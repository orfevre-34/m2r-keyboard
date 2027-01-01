/*
 * M2R 動的ロータリーエンコーダー制御モジュール。
 * (7d2e0004 の Write 0x06〜0x08 とトラックボール感度の追加ペイロードは m2r_trackball.c が担当し、
 *  ここから呼び出します)
 *
 * 機能:
 *   1. Alt 保持型ウィンドウスイッチャー (Layer 保持中は LALT を維持し、回転で Tab / Shift+Tab、
 *      Layer 解放で LALT を離して選択ウィンドウを確定。Layer 0 時は安全タイムアウトで自動確定)
 *   2. BLE GATT (7d2e0004) からのレイヤー別動作・方向反転・通常/高速スクロール速度の即時切替
 *   3. Zephyr settings (NVS "m2r/enc") による本体永続保存とリセット
 *   4. m2r,behavior-encoder (#sensor-binding-cells = <0>) および
 *      m2r,behavior-encoder-var (#sensor-binding-cells = <2>) ドライバ実装
 */

#include <errno.h>
#include <stdlib.h>
#include <string.h>

#include <zephyr/device.h>
#include <zephyr/drivers/sensor.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/byteorder.h>
#if IS_ENABLED(CONFIG_SETTINGS)
#include <zephyr/settings/settings.h>
#endif

#include <drivers/behavior.h>
#include <drivers/input_processor.h>
#include <dt-bindings/zmk/keys.h>
#include <dt-bindings/zmk/pointing.h>
#include <zmk/behavior.h>
#include <zmk/behavior_queue.h>
#include <zmk/event_manager.h>
#include <zmk/events/ble_active_profile_changed.h>
#include <zmk/events/endpoint_changed.h>
#include <zmk/events/layer_state_changed.h>
#include <zmk/events/position_state_changed.h>
#include <zmk/keymap.h>
#include <zmk/sensors.h>
#include <zmk/virtual_key_position.h>

#include "m2r_encoder.h"
#include "m2r_host_os.h"

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

#define M2R_ENC_SETTINGS_KEY "m2r/enc"
#define M2R_ENC_DEFAULT_SCROLL_NORMAL 100
#define M2R_ENC_DEFAULT_SCROLL_FAST 300
#define M2R_ENC_SCROLL_MIN 10
#define M2R_ENC_SCROLL_NORMAL_MAX 1000
#define M2R_ENC_SCROLL_FAST_MAX 1500
#define M2R_ENC_WIN_SW_ALT_LEAD_MS 10
#define M2R_ENC_WIN_SW_LAYER0_TIMEOUT_MS 1200

struct m2r_enc_layer_cfg {
    uint8_t mode;
    uint8_t flags;
    uint32_t cw_keycode;
    uint32_t ccw_keycode;
};

struct m2r_enc_persisted {
    uint8_t version;
    uint8_t reserved;
    uint16_t scroll_normal;
    uint16_t scroll_fast;
    struct m2r_enc_layer_cfg layers[M2R_ENC_MAX_LAYERS];
};

static struct k_mutex enc_mutex;
static struct m2r_enc_persisted enc_state = {
    .version = M2R_ENC_PROTOCOL_VERSION,
    .reserved = 0,
    .scroll_normal = M2R_ENC_DEFAULT_SCROLL_NORMAL,
    .scroll_fast = M2R_ENC_DEFAULT_SCROLL_FAST,
};
static uint16_t default_scroll_normal = M2R_ENC_DEFAULT_SCROLL_NORMAL;
static uint16_t default_scroll_fast = M2R_ENC_DEFAULT_SCROLL_FAST;
static bool enc_dirty = false;
static bool enc_settings_loaded = false;

/* ウィンドウスイッチャー Alt/Cmd 保持状態 */
static bool win_sw_alt_held = false;
static uint8_t win_sw_layer = 0;
static uint32_t win_sw_mod_key = LALT;
static const char *win_sw_kp_dev = NULL;
static struct k_work_delayable win_sw_timeout_work;

/* NVS 保存・リセット用の遅延ワーク */
static struct k_work_delayable persist_work;
static uint8_t pending_persist_op = 0;

#if ZMK_KEYMAP_HAS_SENSORS
static struct sensor_value enc_remainder[ZMK_KEYMAP_SENSORS_LEN][ZMK_KEYMAP_LAYERS_LEN];
static int enc_triggers[ZMK_KEYMAP_SENSORS_LEN][ZMK_KEYMAP_LAYERS_LEN];
#endif

static uint8_t clamped_layer_count(void) {
    return (uint8_t)MIN((int)ZMK_KEYMAP_LAYERS_LEN, M2R_ENC_MAX_LAYERS);
}

static uint16_t clamp_u16(uint16_t v, uint16_t lo, uint16_t hi) {
    if (v < lo) {
        return lo;
    }
    if (v > hi) {
        return hi;
    }
    return v;
}

static void release_win_switcher_alt(void) {
    k_mutex_lock(&enc_mutex, K_FOREVER);
    bool held = win_sw_alt_held;
    uint32_t mod_key = win_sw_mod_key;
    const char *kp_dev = win_sw_kp_dev;
    win_sw_alt_held = false;
    win_sw_layer = 0;
    win_sw_mod_key = LALT;
    k_mutex_unlock(&enc_mutex);

    if (!held || !kp_dev) {
        return;
    }

    k_work_cancel_delayable(&win_sw_timeout_work);

    struct zmk_behavior_binding_event rel_ev = {
        .layer = 0,
        .position = ZMK_VIRTUAL_KEY_POSITION_SENSOR(0),
        .timestamp = k_uptime_get(),
#if IS_ENABLED(CONFIG_ZMK_SPLIT)
        .source = ZMK_POSITION_STATE_CHANGE_SOURCE_LOCAL,
#endif
    };
    struct zmk_behavior_binding alt_bind = {
        .behavior_dev = kp_dev,
        .param1 = mod_key,
        .param2 = 0,
    };
    zmk_behavior_queue_add(&rel_ev, alt_bind, false, 0);
}

static void win_sw_timeout_work_cb(struct k_work *work) {
    ARG_UNUSED(work);
    release_win_switcher_alt();
}

static void persist_work_cb(struct k_work *work) {
    ARG_UNUSED(work);

    k_mutex_lock(&enc_mutex, K_FOREVER);
    uint8_t op = pending_persist_op;
    pending_persist_op = 0;
    struct m2r_enc_persisted snapshot = enc_state;
    k_mutex_unlock(&enc_mutex);

#if IS_ENABLED(CONFIG_SETTINGS)
    if (op == M2R_ENC_CMD_SAVE) {
        int err = settings_save_one(M2R_ENC_SETTINGS_KEY, &snapshot, sizeof(snapshot));
        if (err == 0) {
            k_mutex_lock(&enc_mutex, K_FOREVER);
            enc_dirty = false;
            k_mutex_unlock(&enc_mutex);
            LOG_INF("Saved M2R encoder settings to NVS");
        } else {
            LOG_ERR("Failed to save M2R encoder settings: %d", err);
        }
    } else if (op == M2R_ENC_CMD_RESET) {
        int err = settings_delete(M2R_ENC_SETTINGS_KEY);
        if (err == 0 || err == -ENOENT) {
            k_mutex_lock(&enc_mutex, K_FOREVER);
            enc_dirty = false;
            k_mutex_unlock(&enc_mutex);
            LOG_INF("Reset M2R encoder settings in NVS");
        } else {
            LOG_ERR("Failed to delete M2R encoder settings: %d", err);
        }
    }
#else
    ARG_UNUSED(op);
    ARG_UNUSED(snapshot);
#endif
}

#if IS_ENABLED(CONFIG_SETTINGS)
static int m2r_enc_settings_set(const char *name, size_t len, settings_read_cb read_cb,
                                void *cb_arg) {
    ARG_UNUSED(name);
    if (len != sizeof(struct m2r_enc_persisted)) {
        LOG_WRN("Ignoring M2R encoder settings with unexpected length: %u", (unsigned)len);
        return -EINVAL;
    }

    struct m2r_enc_persisted loaded;
    int rc = read_cb(cb_arg, &loaded, sizeof(loaded));
    if (rc < 0) {
        return rc;
    }
    if (loaded.version != M2R_ENC_PROTOCOL_VERSION) {
        LOG_WRN("Ignoring M2R encoder settings with unsupported version: %u", loaded.version);
        return -EINVAL;
    }

    loaded.scroll_normal =
        clamp_u16(loaded.scroll_normal, M2R_ENC_SCROLL_MIN, M2R_ENC_SCROLL_NORMAL_MAX);
    loaded.scroll_fast =
        clamp_u16(loaded.scroll_fast, M2R_ENC_SCROLL_MIN, M2R_ENC_SCROLL_FAST_MAX);
    for (int i = 0; i < M2R_ENC_MAX_LAYERS; i++) {
        if (loaded.layers[i].mode > M2R_ENC_MODE_MAX) {
            loaded.layers[i].mode = M2R_ENC_MODE_KEYMAP;
        }
        loaded.layers[i].flags &= M2R_ENC_FLAG_INVERT;
    }

    k_mutex_lock(&enc_mutex, K_FOREVER);
    enc_state = loaded;
    enc_dirty = false;
    enc_settings_loaded = true;
    k_mutex_unlock(&enc_mutex);

    LOG_INF("Loaded M2R encoder settings from NVS (normal=%u, fast=%u)", loaded.scroll_normal,
            loaded.scroll_fast);
    return 0;
}

SETTINGS_STATIC_HANDLER_DEFINE(m2r_enc, M2R_ENC_SETTINGS_KEY, NULL, m2r_enc_settings_set, NULL,
                               NULL);
#endif

/* モードとホスト OS に応じた CW / CCW プリセットキーコードを解決する */
static bool resolve_preset_keycodes(uint8_t mode, bool is_mac, uint32_t *cw, uint32_t *ccw) {
    switch (mode) {
    case M2R_ENC_MODE_TAB_SWITCH:
        *cw = LC(TAB);
        *ccw = LC(LS(TAB));
        return true;
    case M2R_ENC_MODE_DESK_SWITCH:
        *cw = is_mac ? LC(RIGHT) : LG(LC(RIGHT));
        *ccw = is_mac ? LC(LEFT) : LG(LC(LEFT));
        return true;
    case M2R_ENC_MODE_VOLUME:
        *cw = C_VOL_UP;
        *ccw = C_VOL_DN;
        return true;
    case M2R_ENC_MODE_ARROW_UD:
        *cw = UP;
        *ccw = DOWN;
        return true;
    case M2R_ENC_MODE_ARROW_LR:
        *cw = LEFT;
        *ccw = RIGHT;
        return true;
    case M2R_ENC_MODE_PAGE:
        *cw = PG_UP;
        *ccw = PG_DN;
        return true;
    case M2R_ENC_MODE_ZOOM:
        *cw = is_mac ? LG(PLUS) : LC(PLUS);
        *ccw = is_mac ? LG(MINUS) : LC(MINUS);
        return true;
    case M2R_ENC_MODE_UNDO_REDO:
        *cw = is_mac ? LG(LS(Z)) : LC(Y);
        *ccw = is_mac ? LG(Z) : LC(Z);
        return true;
    default:
        return false;
    }
}

/* m2r.keymap 上の &m2r_enc_kp CW CCW が OS 依存プリセットと一致する場合はプリセットモードへ昇格 */
static bool match_os_preset_pair(uint32_t cw, uint32_t ccw, uint8_t *out_mode, bool *out_invert) {
    static const uint8_t candidates[] = {
        M2R_ENC_MODE_DESK_SWITCH,
        M2R_ENC_MODE_ZOOM,
        M2R_ENC_MODE_UNDO_REDO,
    };
    for (size_t i = 0; i < ARRAY_SIZE(candidates); i++) {
        uint32_t w_cw = 0;
        uint32_t w_ccw = 0;
        resolve_preset_keycodes(candidates[i], false, &w_cw, &w_ccw);
        if (cw == w_cw && ccw == w_ccw) {
            *out_mode = candidates[i];
            *out_invert = false;
            return true;
        }
        if (cw == w_ccw && ccw == w_cw) {
            *out_mode = candidates[i];
            *out_invert = true;
            return true;
        }
    }
    return false;
}

/* 共通エンコーダー実行エンジン */
static int execute_encoder_action(struct zmk_behavior_binding_event event, int triggers,
                                  uint8_t mode, bool invert, uint32_t custom_cw,
                                  uint32_t custom_ccw, int tap_ms, const char *kp_dev,
                                  const char *scroll_dev) {
    if (triggers == 0) {
        return ZMK_BEHAVIOR_TRANSPARENT;
    }

    if (mode == M2R_ENC_MODE_NONE) {
        return ZMK_BEHAVIOR_OPAQUE;
    }

    bool cw = triggers > 0;
    int count = cw ? triggers : -triggers;
    if (invert) {
        cw = !cw;
    }

#if IS_ENABLED(CONFIG_ZMK_SPLIT)
    event.source = ZMK_POSITION_STATE_CHANGE_SOURCE_LOCAL;
#endif

    /* 1. 通常 / 高速スクロール (macOS スクロール反転オプション連動) */
    if (mode == M2R_ENC_MODE_SCROLL || mode == M2R_ENC_MODE_SCROLL_FAST) {
        if (m2r_host_os_mac_invert_scroll()) {
            cw = !cw;
        }
        k_mutex_lock(&enc_mutex, K_FOREVER);
        int16_t mag = (int16_t)(mode == M2R_ENC_MODE_SCROLL_FAST ? enc_state.scroll_fast
                                                                 : enc_state.scroll_normal);
        k_mutex_unlock(&enc_mutex);

        int16_t delta = cw ? mag : (int16_t)(-mag);
        struct zmk_behavior_binding scrl_bind = {
            .behavior_dev = scroll_dev,
            .param1 = MOVE_Y(delta),
            .param2 = 0,
        };
        for (int i = 0; i < count; i++) {
            zmk_behavior_queue_add(&event, scrl_bind, true, tap_ms);
            zmk_behavior_queue_add(&event, scrl_bind, false, 0);
        }
        return ZMK_BEHAVIOR_OPAQUE;
    }

    /* 2. Alt / Cmd 保持型ウィンドウスイッチャー (Windows=LALT, macOS=LGUI) */
    if (mode == M2R_ENC_MODE_WIN_SWITCH) {
        bool need_mod_press = false;
        uint32_t mod_key = m2r_host_os_is_macos() ? LGUI : LALT;

        k_mutex_lock(&enc_mutex, K_FOREVER);
        if (!win_sw_alt_held) {
            win_sw_alt_held = true;
            win_sw_layer = event.layer;
            win_sw_mod_key = mod_key;
            win_sw_kp_dev = kp_dev;
            need_mod_press = true;
        }
        uint8_t held_layer = win_sw_layer;
        uint32_t active_mod = win_sw_mod_key;
        k_mutex_unlock(&enc_mutex);

        if (need_mod_press) {
            struct zmk_behavior_binding mod_bind = {
                .behavior_dev = kp_dev,
                .param1 = active_mod,
                .param2 = 0,
            };
            zmk_behavior_queue_add(&event, mod_bind, true, M2R_ENC_WIN_SW_ALT_LEAD_MS);
        }

        struct zmk_behavior_binding step_bind = {
            .behavior_dev = kp_dev,
            .param1 = cw ? TAB : LS(TAB),
            .param2 = 0,
        };
        for (int i = 0; i < count; i++) {
            zmk_behavior_queue_add(&event, step_bind, true, tap_ms);
            zmk_behavior_queue_add(&event, step_bind, false, 0);
        }

        /* Layer 0 (Base) で使われた場合はレイヤー解放が来ないため、安全タイマーで自動確定する */
        if (held_layer == 0) {
            k_work_reschedule(&win_sw_timeout_work, K_MSEC(M2R_ENC_WIN_SW_LAYER0_TIMEOUT_MS));
        }
        return ZMK_BEHAVIOR_OPAQUE;
    }

    /* 3. キープレス系プリセット / カスタム CW・CCW */
    bool is_mac = m2r_host_os_is_macos();
    uint32_t cw_code = 0;
    uint32_t ccw_code = 0;
    if (mode == M2R_ENC_MODE_CUSTOM_KP) {
        cw_code = custom_cw;
        ccw_code = custom_ccw;
    } else if (!resolve_preset_keycodes(mode, is_mac, &cw_code, &ccw_code)) {
        return ZMK_BEHAVIOR_TRANSPARENT;
    }

    uint32_t code = cw ? cw_code : ccw_code;
    if (code == 0) {
        return ZMK_BEHAVIOR_OPAQUE;
    }

    struct zmk_behavior_binding kp_bind = {
        .behavior_dev = kp_dev,
        .param1 = code,
        .param2 = 0,
    };
    for (int i = 0; i < count; i++) {
        zmk_behavior_queue_add(&event, kp_bind, true, tap_ms);
        zmk_behavior_queue_add(&event, kp_bind, false, 0);
    }
    return ZMK_BEHAVIOR_OPAQUE;
}

#if ZMK_KEYMAP_HAS_SENSORS
static int m2r_enc_common_accept_data(struct zmk_behavior_binding *binding,
                                      struct zmk_behavior_binding_event event,
                                      const struct zmk_sensor_config *sensor_config,
                                      size_t channel_data_size,
                                      const struct zmk_sensor_channel_data *channel_data) {
    ARG_UNUSED(binding);
    ARG_UNUSED(channel_data_size);

    int sensor_index = ZMK_SENSOR_POSITION_FROM_VIRTUAL_KEY_POSITION(event.position);
    if (sensor_index < 0 || sensor_index >= ZMK_KEYMAP_SENSORS_LEN ||
        event.layer >= ZMK_KEYMAP_LAYERS_LEN) {
        return -EINVAL;
    }

    const struct sensor_value value = channel_data[0].value;
    int triggers;

    if (value.val1 == 0) {
        triggers = value.val2;
    } else {
        struct sensor_value remainder = enc_remainder[sensor_index][event.layer];
        remainder.val1 += value.val1;
        remainder.val2 += value.val2;

        if (abs(remainder.val2) >= 1000000) {
            remainder.val1 += remainder.val2 / 1000000;
            remainder.val2 %= 1000000;
        }

        int trigger_degrees = 360 / MAX(1, sensor_config->triggers_per_rotation);
        triggers = remainder.val1 / trigger_degrees;
        remainder.val1 %= trigger_degrees;

        enc_remainder[sensor_index][event.layer] = remainder;
    }

    enc_triggers[sensor_index][event.layer] = triggers;
    return 0;
}
#endif

#define MOUSE_NODE DT_NODELABEL(zip_m2r_temp_layer)
#define LISTENER DT_NODELABEL(trackball_listener)
#if DT_NODE_HAS_STATUS(MOUSE_NODE, okay)
static atomic_t mouse_disabled;

static int mouse_load(const char *name, size_t len, settings_read_cb read_cb, void *arg) {
    uint8_t disabled;
    if (len != 1 || read_cb(arg, &disabled, 1) != 1 || disabled > 1) {
        return -EINVAL;
    }
    atomic_set(&mouse_disabled, disabled);
    return 0;
}

SETTINGS_STATIC_HANDLER_DEFINE(m2r_mouse, "m2r/mouse", NULL, mouse_load, NULL, NULL);

static int mouse_event(const struct device *dev, struct input_event *event, uint32_t layer,
                       uint32_t timeout, struct zmk_input_processor_state *state) {
    if (atomic_get(&mouse_disabled)) {
        return ZMK_INPUT_PROC_CONTINUE;
    }
    for (int i = 0; i < ZMK_KEYMAP_LAYERS_LEN; i++) {
        if (zmk_keymap_layer_index_to_id(i) == layer) {
            return zmk_input_processor_handle_event(DEVICE_DT_GET(DT_PHANDLE(MOUSE_NODE, processor)),
                                                    event, layer, timeout, state);
        }
    }
    return ZMK_INPUT_PROC_CONTINUE;
}

static struct zmk_input_processor_driver_api mouse_api = { .handle_event = mouse_event };
DEVICE_DT_DEFINE(MOUSE_NODE, NULL, NULL, NULL, NULL, POST_KERNEL,
                 CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &mouse_api);

#if DT_PROP_HAS_IDX(LISTENER, input_processors, 0)
#if DT_SAME_NODE(DT_PHANDLE_BY_IDX(LISTENER, input_processors, 0), MOUSE_NODE)
#define MOUSE_TARGET DT_PHA_BY_IDX(LISTENER, input_processors, 0, param1)
#endif
#endif
#endif

/* Hold timing: 10 ms units, bit 0 = prefer modifier, bit 1 = save (write)
 * or unsaved (read). The hot path reads one coherent atomic snapshot. */
#define HOLD_KEY "m2r/hold"
#define HOLD_DEFAULT (16 | (20 << 8))
static atomic_t hold_value = ATOMIC_INIT(HOLD_DEFAULT);
static atomic_t hold_saved = ATOMIC_INIT(HOLD_DEFAULT);

static int hold_apply(const uint8_t *v, bool persist, bool loading) {
    if (v[0] < 8 || v[0] > 35 || v[1] < 8 || v[1] > 35 || v[2] > 1) return -EINVAL;
    atomic_val_t packed = v[0] | (v[1] << 8) | (v[2] << 16);
    if (persist && packed != atomic_get(&hold_saved)) {
        int err = settings_save_one(HOLD_KEY, v, 3);
        if (err) return err;
    }
    if (persist || loading) atomic_set(&hold_saved, packed);
    atomic_set(&hold_value, packed);
    return 0;
}

static int hold_load(const char *name, size_t len, settings_read_cb read_cb, void *arg) {
    uint8_t v[3];
    if (len != sizeof(v) || read_cb(arg, v, len) != len) return -EINVAL;
    return hold_apply(v, false, true);
}
SETTINGS_STATIC_HANDLER_DEFINE(m2r_hold, HOLD_KEY, NULL, hold_load, NULL, NULL);

void m2r_hold_adjust(const char *name, int *term_ms, bool *prefer) {
    atomic_val_t v = atomic_get(&hold_value);
    if (!strcmp(name, DEVICE_DT_NAME(DT_NODELABEL(mt)))) {
        *term_ms = (v & 255) * 10;
        *prefer = (v & BIT(16)) != 0;
    } else if (!strcmp(name, DEVICE_DT_NAME(DT_NODELABEL(lt)))) {
        *term_ms = ((v >> 8) & 255) * 10;
    }
}

/* ---------- BLE GATT シリアライズ / Write ハンドラ ---------- */

/* Only the opt-in flag and aggregate counts survive a reboot. */
#define DIAG_KEY "m2r/diag1"
static struct k_spinlock diag_lock;
static K_MUTEX_DEFINE(diag_store_lock);
static struct diag_state {
    uint32_t enabled;
    uint32_t presses[M2R_DIAG_KEYS];
} diag;
static uint8_t held[6];

static int diag_load(const char *name, size_t len, settings_read_cb read_cb, void *arg) {
    struct diag_state saved;
    if (len != sizeof(saved) || read_cb(arg, &saved, len) != len || saved.enabled > 1) return -EINVAL;
    k_spinlock_key_t key = k_spin_lock(&diag_lock);
    diag = saved;
    k_spin_unlock(&diag_lock, key);
    return 0;
}
SETTINGS_STATIC_HANDLER_DEFINE(m2r_diag_store, DIAG_KEY, NULL, diag_load, NULL, NULL);

/* Serialize flash writes without blocking key events. Action 2 clears only the counts. */
static int diag_save(int action) {
    k_mutex_lock(&diag_store_lock, K_FOREVER);
    k_spinlock_key_t key = k_spin_lock(&diag_lock);
    struct diag_state saved = diag;
    k_spin_unlock(&diag_lock, key);
    if (action == 2) memset(saved.presses, 0, sizeof(saved.presses));
    else if (action >= 0) saved.enabled = action;
    int err = settings_save_one(DIAG_KEY, &saved, sizeof(saved));
    if (!err && action >= 0) {
        key = k_spin_lock(&diag_lock);
        if (action == 2) memset(diag.presses, 0, sizeof(diag.presses));
        diag.enabled = saved.enabled;
        if (!diag.enabled) memset(held, 0, sizeof(held));
        k_spin_unlock(&diag_lock, key);
    }
    k_mutex_unlock(&diag_store_lock);
    return err;
}

static void diag_checkpoint(struct k_work *work);
static K_WORK_DELAYABLE_DEFINE(diag_work, diag_checkpoint);
static void diag_checkpoint(struct k_work *work) {
    if (diag_save(-1)) k_work_schedule(&diag_work, K_MINUTES(15));
}

static int diag_position(const zmk_event_t *eh) {
    const struct zmk_position_state_changed *ev = as_zmk_position_state_changed(eh);
    if (!ev || ev->position >= M2R_DIAG_KEYS) return ZMK_EV_EVENT_BUBBLE;
    unsigned int i = ev->position;
    k_spinlock_key_t key = k_spin_lock(&diag_lock);
    bool changed = false;
    if (diag.enabled) {
        uint8_t mask = BIT(i % 8);
        if (ev->state) {
            if (!(held[i / 8] & mask) && diag.presses[i] < UINT32_MAX) {
                diag.presses[i]++;
                changed = true;
            }
            held[i / 8] |= mask;
        } else {
            held[i / 8] &= ~mask;
        }
    }
    k_spin_unlock(&diag_lock, key);
    /* Schedule once from the first press, not 15 minutes after the last press. */
    if (changed) k_work_schedule(&diag_work, K_MINUTES(15));
    return ZMK_EV_EVENT_BUBBLE;
}
ZMK_LISTENER(m2r_diag, diag_position);
ZMK_SUBSCRIPTION(m2r_diag, zmk_position_state_changed);

static void diag_read(uint8_t *out) {
    uint32_t sent = 0, missed = 0, reconnects = 0;
#if IS_ENABLED(CONFIG_M2R_RF)
    extern void m2r_rf_quality(uint32_t *, uint32_t *, uint32_t *);
    m2r_rf_quality(&sent, &missed, &reconnects);
#endif
    out[0] = 0xd2;
    sys_put_le32(sent, out + 2);
    sys_put_le32(missed, out + 6);
    sys_put_le32(reconnects, out + 10);
    k_spinlock_key_t key = k_spin_lock(&diag_lock);
    out[1] = diag.enabled;
    memcpy(out + 14, held, sizeof(held));
    for (int i = 0; i < M2R_DIAG_KEYS; i++) sys_put_le32(diag.presses[i], out + 20 + i * 4);
    k_spin_unlock(&diag_lock, key);
}

size_t m2r_encoder_serialize_state(uint8_t *buf, size_t max_len) {
    uint8_t layer_count = clamped_layer_count();
    size_t total = M2R_ENC_HEADER_SIZE + (size_t)layer_count * M2R_ENC_LAYER_ENTRY_SIZE;
    if (max_len < total) {
        return 0;
    }

    k_mutex_lock(&enc_mutex, K_FOREVER);
    buf[0] = M2R_ENC_PROTOCOL_VERSION;
    buf[1] = layer_count;
    sys_put_le16(enc_state.scroll_normal, &buf[2]);
    sys_put_le16(enc_state.scroll_fast, &buf[4]);
    buf[6] = enc_dirty ? 0x01 : 0x00;
#ifdef MOUSE_TARGET
    buf[7] = 0x80 | (atomic_get(&mouse_disabled) ? 0 : 0x40) | MOUSE_TARGET;
#else
    buf[7] = 0;
#endif

    for (uint8_t i = 0; i < layer_count; i++) {
        uint8_t *slot = &buf[M2R_ENC_HEADER_SIZE + (size_t)i * M2R_ENC_LAYER_ENTRY_SIZE];
        const struct m2r_enc_layer_cfg *cfg = &enc_state.layers[i];
        slot[0] = cfg->mode;
        slot[1] = cfg->flags;
        sys_put_le32(cfg->cw_keycode, &slot[2]);
        sys_put_le32(cfg->ccw_keycode, &slot[6]);
    }
    k_mutex_unlock(&enc_mutex);

    /* 既存部分のバイト列は変えず、直後にトラックボール感度を追加する (対応しない構成では 0 バイト) */
    total += m2r_trackball_serialize(&buf[total], max_len - total);
    if (max_len - total >= 4) {
        atomic_val_t v = atomic_get(&hold_value);
        buf[total++] = 0x48;
        buf[total++] = v & 255;
        buf[total++] = (v >> 8) & 255;
        buf[total++] = (v >> 16) | (v != atomic_get(&hold_saved) ? 2 : 0);
    }
    if (max_len - total >= M2R_DIAG_SIZE) {
        diag_read(buf + total);
        total += M2R_DIAG_SIZE;
        if (max_len - total >= 1 + M2R_ASSIGN_SIZE) {
            buf[total++] = 0x4c;
            m2r_assignment_read(buf + total);
            total += M2R_ASSIGN_SIZE;
        }
    }
    return total;
}

int m2r_encoder_handle_write(const uint8_t *data, size_t len) {
    if (!data || len < 1) {
        return -EINVAL;
    }

    uint8_t cmd = data[0];
    uint8_t layer_count = clamped_layer_count();

    switch (cmd) {
    case 0x0d: return m2r_assignment_save(data + 1, len - 1);
    case 0x0c: {
        if (len != 2 || data[1] > 2) return -EINVAL;
        return diag_save(data[1]);
    }
    case 0x0b: {
        if (len != 4 || data[3] > 3) return -EINVAL;
        uint8_t values[] = {data[1], data[2], data[3] & 1};
        return hold_apply(values, data[3] & 2, false);
    }
#ifdef MOUSE_TARGET
    case 0x05: {
        if (len != 2 || data[1] > 1) return -EINVAL;
        uint8_t disabled = !data[1];
        int err = settings_save_one("m2r/mouse", &disabled, sizeof(disabled));
        if (!err) atomic_set(&mouse_disabled, disabled);
        return err;
    }
#endif
    case M2R_ENC_CMD_SET_LAYER: {
        if (len < 12) {
            return -EINVAL;
        }
        uint8_t layer = data[1];
        uint8_t mode = data[2];
        uint8_t flags = data[3] & M2R_ENC_FLAG_INVERT;
        uint32_t cw = sys_get_le32(&data[4]);
        uint32_t ccw = sys_get_le32(&data[8]);

        if (layer >= layer_count || mode > M2R_ENC_MODE_MAX) {
            return -EDOM;
        }

        /* ウィンドウスイッチャー実行中のレイヤーが変更された場合は安全に Alt を解放 */
        if (win_sw_alt_held && win_sw_layer == layer && mode != M2R_ENC_MODE_WIN_SWITCH) {
            release_win_switcher_alt();
        }

        k_mutex_lock(&enc_mutex, K_FOREVER);
        enc_state.layers[layer].mode = mode;
        enc_state.layers[layer].flags = flags;
        enc_state.layers[layer].cw_keycode = cw;
        enc_state.layers[layer].ccw_keycode = ccw;
        enc_dirty = true;
        k_mutex_unlock(&enc_mutex);
        return 0;
    }

    case M2R_ENC_CMD_SET_SPEEDS: {
        if (len < 5) {
            return -EINVAL;
        }
        uint16_t norm =
            clamp_u16(sys_get_le16(&data[1]), M2R_ENC_SCROLL_MIN, M2R_ENC_SCROLL_NORMAL_MAX);
        uint16_t fast =
            clamp_u16(sys_get_le16(&data[3]), M2R_ENC_SCROLL_MIN, M2R_ENC_SCROLL_FAST_MAX);

        k_mutex_lock(&enc_mutex, K_FOREVER);
        enc_state.scroll_normal = norm;
        enc_state.scroll_fast = fast;
        enc_dirty = true;
        k_mutex_unlock(&enc_mutex);
        return 0;
    }

    case M2R_TB_CMD_SET:
    case M2R_TB_CMD_SET_PRECISION:
    case M2R_TB_CMD_SET_IDLE:
    case M2R_TB_CMD_SAVE:
    case M2R_TB_CMD_RESET:
        return m2r_trackball_handle_write(data, len);

    case M2R_ENC_CMD_SAVE:
        k_mutex_lock(&enc_mutex, K_FOREVER);
        pending_persist_op = M2R_ENC_CMD_SAVE;
        k_mutex_unlock(&enc_mutex);
        k_work_reschedule(&persist_work, K_MSEC(50));
        return 0;

    case M2R_ENC_CMD_RESET:
        release_win_switcher_alt();
        k_mutex_lock(&enc_mutex, K_FOREVER);
        memset(enc_state.layers, 0, sizeof(enc_state.layers));
        enc_state.scroll_normal = default_scroll_normal;
        enc_state.scroll_fast = default_scroll_fast;
        enc_dirty = false;
        pending_persist_op = M2R_ENC_CMD_RESET;
        k_mutex_unlock(&enc_mutex);
        k_work_reschedule(&persist_work, K_MSEC(50));
        return 0;

    default:
        return -ENOTSUP;
    }
}

/* ---------- レイヤー変更 / 出力先変更リスナー (Alt/Cmd 保持解放) ---------- */

static int m2r_enc_layer_event_cb(const zmk_event_t *eh) {
    if (as_zmk_endpoint_changed(eh) || as_zmk_ble_active_profile_changed(eh)) {
        release_win_switcher_alt();
        return 0;
    }

    if (!as_zmk_layer_state_changed(eh)) {
        return 0;
    }

    k_mutex_lock(&enc_mutex, K_FOREVER);
    bool should_release =
        win_sw_alt_held && win_sw_layer > 0 && !zmk_keymap_layer_active(win_sw_layer);
    k_mutex_unlock(&enc_mutex);

    if (should_release) {
        release_win_switcher_alt();
    }
    return 0;
}

ZMK_LISTENER(m2r_encoder_layer, m2r_enc_layer_event_cb);
ZMK_SUBSCRIPTION(m2r_encoder_layer, zmk_layer_state_changed);
ZMK_SUBSCRIPTION(m2r_encoder_layer, zmk_endpoint_changed);
#if IS_ENABLED(CONFIG_ZMK_BLE)
ZMK_SUBSCRIPTION(m2r_encoder_layer, zmk_ble_active_profile_changed);
#endif

static int m2r_encoder_sys_init(void) {
    k_mutex_init(&enc_mutex);
    k_work_init_delayable(&win_sw_timeout_work, win_sw_timeout_work_cb);
    k_work_init_delayable(&persist_work, persist_work_cb);
    return 0;
}

SYS_INIT(m2r_encoder_sys_init, POST_KERNEL, CONFIG_KERNEL_INIT_PRIORITY_OBJECTS);

/* ---------- Behavior 1: m2r,behavior-encoder (#sensor-binding-cells = <0>) ---------- */

#if ZMK_KEYMAP_HAS_SENSORS

#define DT_DRV_COMPAT m2r_behavior_encoder

struct m2r_encoder_config {
    uint8_t default_mode;
    bool invert;
    uint16_t scroll_val;
    int tap_ms;
    const char *kp_dev;
    const char *scroll_dev;
};

static int m2r_encoder_inst_init(const struct device *dev) {
    const struct m2r_encoder_config *cfg = dev->config;
    if (cfg->scroll_val >= M2R_ENC_SCROLL_MIN) {
        if (cfg->default_mode == M2R_ENC_MODE_SCROLL) {
            uint16_t v =
                clamp_u16(cfg->scroll_val, M2R_ENC_SCROLL_MIN, M2R_ENC_SCROLL_NORMAL_MAX);
            default_scroll_normal = v;
            if (!enc_settings_loaded) {
                enc_state.scroll_normal = v;
            }
        } else if (cfg->default_mode == M2R_ENC_MODE_SCROLL_FAST) {
            uint16_t v = clamp_u16(cfg->scroll_val, M2R_ENC_SCROLL_MIN, M2R_ENC_SCROLL_FAST_MAX);
            default_scroll_fast = v;
            if (!enc_settings_loaded) {
                enc_state.scroll_fast = v;
            }
        }
    }
    return 0;
}

static int m2r_encoder_process(struct zmk_behavior_binding *binding,
                               struct zmk_behavior_binding_event event,
                               enum behavior_sensor_binding_process_mode mode) {
    const struct device *dev = zmk_behavior_get_binding(binding->behavior_dev);
    const struct m2r_encoder_config *cfg = dev->config;
    int sensor_index = ZMK_SENSOR_POSITION_FROM_VIRTUAL_KEY_POSITION(event.position);

    if (sensor_index < 0 || sensor_index >= ZMK_KEYMAP_SENSORS_LEN ||
        event.layer >= ZMK_KEYMAP_LAYERS_LEN) {
        return ZMK_BEHAVIOR_TRANSPARENT;
    }

    if (mode != BEHAVIOR_SENSOR_BINDING_PROCESS_MODE_TRIGGER) {
        enc_triggers[sensor_index][event.layer] = 0;
        return ZMK_BEHAVIOR_TRANSPARENT;
    }

    int triggers = enc_triggers[sensor_index][event.layer];
    if (triggers == 0) {
        return ZMK_BEHAVIOR_TRANSPARENT;
    }

    uint8_t eff_mode = cfg->default_mode;
    bool eff_invert = cfg->invert;
    uint32_t custom_cw = 0;
    uint32_t custom_ccw = 0;

    if (event.layer < M2R_ENC_MAX_LAYERS) {
        k_mutex_lock(&enc_mutex, K_FOREVER);
        const struct m2r_enc_layer_cfg *ov = &enc_state.layers[event.layer];
        if (ov->mode != M2R_ENC_MODE_KEYMAP) {
            eff_mode = ov->mode;
            eff_invert = (ov->flags & M2R_ENC_FLAG_INVERT) != 0;
            custom_cw = ov->cw_keycode;
            custom_ccw = ov->ccw_keycode;
        }
        k_mutex_unlock(&enc_mutex);
    }

    return execute_encoder_action(event, triggers, eff_mode, eff_invert, custom_cw, custom_ccw,
                                  cfg->tap_ms, cfg->kp_dev, cfg->scroll_dev);
}

static const struct behavior_driver_api m2r_encoder_driver_api = {
    .sensor_binding_accept_data = m2r_enc_common_accept_data,
    .sensor_binding_process = m2r_encoder_process,
};

#define M2R_ENC_INST(n)                                                                            \
    static const struct m2r_encoder_config m2r_encoder_config_##n = {                              \
        .default_mode = DT_INST_PROP_OR(n, default_mode, M2R_ENC_MODE_SCROLL),                     \
        .invert = DT_INST_PROP_OR(n, invert, false),                                               \
        .scroll_val = DT_INST_PROP_OR(n, scroll_val, 0),                                           \
        .tap_ms = DT_INST_PROP_OR(n, tap_ms, 20),                                                  \
        .kp_dev = DEVICE_DT_NAME(DT_INST_PHANDLE(n, kp_behavior)),                                 \
        .scroll_dev = DEVICE_DT_NAME(DT_INST_PHANDLE(n, scroll_behavior)),                         \
    };                                                                                             \
    BEHAVIOR_DT_INST_DEFINE(n, m2r_encoder_inst_init, NULL, NULL, &m2r_encoder_config_##n,         \
                            POST_KERNEL, CONFIG_KERNEL_INIT_PRIORITY_DEFAULT,                      \
                            &m2r_encoder_driver_api);

DT_INST_FOREACH_STATUS_OKAY(M2R_ENC_INST)

#undef DT_DRV_COMPAT

/* ---------- Behavior 2: m2r,behavior-encoder-var (#sensor-binding-cells = <2>) ---------- */

#define DT_DRV_COMPAT m2r_behavior_encoder_var

struct m2r_encoder_var_config {
    int tap_ms;
    const char *kp_dev;
    const char *scroll_dev;
};

static int m2r_encoder_var_process(struct zmk_behavior_binding *binding,
                                   struct zmk_behavior_binding_event event,
                                   enum behavior_sensor_binding_process_mode mode) {
    const struct device *dev = zmk_behavior_get_binding(binding->behavior_dev);
    const struct m2r_encoder_var_config *cfg = dev->config;
    int sensor_index = ZMK_SENSOR_POSITION_FROM_VIRTUAL_KEY_POSITION(event.position);

    if (sensor_index < 0 || sensor_index >= ZMK_KEYMAP_SENSORS_LEN ||
        event.layer >= ZMK_KEYMAP_LAYERS_LEN) {
        return ZMK_BEHAVIOR_TRANSPARENT;
    }

    if (mode != BEHAVIOR_SENSOR_BINDING_PROCESS_MODE_TRIGGER) {
        enc_triggers[sensor_index][event.layer] = 0;
        return ZMK_BEHAVIOR_TRANSPARENT;
    }

    int triggers = enc_triggers[sensor_index][event.layer];
    if (triggers == 0) {
        return ZMK_BEHAVIOR_TRANSPARENT;
    }

    uint8_t eff_mode = M2R_ENC_MODE_CUSTOM_KP;
    bool eff_invert = false;
    uint32_t custom_cw = binding->param1;
    uint32_t custom_ccw = binding->param2;
    (void)match_os_preset_pair(custom_cw, custom_ccw, &eff_mode, &eff_invert);

    if (event.layer < M2R_ENC_MAX_LAYERS) {
        k_mutex_lock(&enc_mutex, K_FOREVER);
        const struct m2r_enc_layer_cfg *ov = &enc_state.layers[event.layer];
        if (ov->mode != M2R_ENC_MODE_KEYMAP) {
            eff_mode = ov->mode;
            eff_invert = (ov->flags & M2R_ENC_FLAG_INVERT) != 0;
            custom_cw = ov->cw_keycode;
            custom_ccw = ov->ccw_keycode;
        }
        k_mutex_unlock(&enc_mutex);
    }

    return execute_encoder_action(event, triggers, eff_mode, eff_invert, custom_cw, custom_ccw,
                                  cfg->tap_ms, cfg->kp_dev, cfg->scroll_dev);
}

static const struct behavior_driver_api m2r_encoder_var_driver_api = {
    .sensor_binding_accept_data = m2r_enc_common_accept_data,
    .sensor_binding_process = m2r_encoder_var_process,
};

#define M2R_ENC_VAR_INST(n)                                                                        \
    static const struct m2r_encoder_var_config m2r_encoder_var_config_##n = {                      \
        .tap_ms = DT_INST_PROP_OR(n, tap_ms, 20),                                                  \
        .kp_dev = DEVICE_DT_NAME(DT_INST_PHANDLE(n, kp_behavior)),                                 \
        .scroll_dev = DEVICE_DT_NAME(DT_INST_PHANDLE(n, scroll_behavior)),                         \
    };                                                                                             \
    BEHAVIOR_DT_INST_DEFINE(n, NULL, NULL, NULL, &m2r_encoder_var_config_##n, POST_KERNEL,         \
                            CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &m2r_encoder_var_driver_api);

DT_INST_FOREACH_STATUS_OKAY(M2R_ENC_VAR_INST)

#undef DT_DRV_COMPAT

#endif /* ZMK_KEYMAP_HAS_SENSORS */
