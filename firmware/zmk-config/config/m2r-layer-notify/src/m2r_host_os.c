/*
 * M2R ホスト OS (Windows / macOS) プロファイル管理 + OS 連動ビヘイビア & スクロール反転プロセッサ。
 *
 * 機能:
 *   1. BT プロファイル (0..N-1) および USB ごとにホスト OS を NVS ("m2r/host_os") へ永続保存
 *   2. 出力先 (USB / BLE / 2.4GHz ドングル) とアクティブ BT プロファイルに応じた現在 OS の自動解決
 *      ドングルは BT スロットを参照しない。決め方は m2r-rf/core/rf_host.h
 *   3. m2r,behavior-os-kp (#binding-cells = <2>): param1=Windows, param2=macOS キー送出
 *   4. m2r,behavior-os-kp-preset (#binding-cells = <0>): hold-tap 用のプリセット OS 分岐キー送出
 *   5. m2r,input-processor-os-scroll (#input-processor-cells = <0>): macOS 時のスクロール方向反転
 */

#include <errno.h>
#include <string.h>

#include <zephyr/device.h>
#include <zephyr/dt-bindings/input/input-event-codes.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#if IS_ENABLED(CONFIG_SETTINGS)
#include <zephyr/settings/settings.h>
#endif

#include <drivers/behavior.h>
#if IS_ENABLED(CONFIG_ZMK_POINTING)
#include <drivers/input_processor.h>
#endif
#include <zmk/behavior.h>
#if IS_ENABLED(CONFIG_ZMK_BLE)
#include <zmk/ble.h>
#endif
#include <zmk/endpoints.h>
#include <zmk/event_manager.h>
#include <zmk/events/keycode_state_changed.h>

#include "m2r_host_os.h"

#if IS_ENABLED(CONFIG_M2R_RF)
#include "m2r_rf.h"
#include "rf_host.h"
#endif

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

#define M2R_HOST_OS_SETTINGS_KEY "m2r/host_os"
#define M2R_OS_KP_MAX_ACTIVE 16

struct m2r_host_os_persisted {
    uint8_t version;
    uint8_t flags;
    uint8_t usb_os;
    uint8_t dongle; /* bit0-1: 手動設定、bit2-3: 最後に判定できた OS。以前は予約(常に 0) */
    uint8_t bt_os[M2R_HOST_OS_MAX_PROFILES];
};

struct m2r_os_kp_pressed_entry {
    bool active;
    uint32_t position;
    uint32_t win_code;
    uint32_t mac_code;
    uint32_t sent_code;
};

static struct k_mutex os_mutex;
static struct m2r_host_os_persisted os_state = {
    .version = M2R_HOST_OS_PROTOCOL_VERSION,
    .flags = 0,
    .usb_os = M2R_HOST_OS_SLOT_AUTO,
    .dongle = 0,
    .bt_os = {0},
};
#if IS_ENABLED(CONFIG_M2R_RF)
static struct rf_host_os dongle_os; /* os_mutex で守る */
/* 自動の判定は、挿し替えの直後に推定から通知へ変わることがあるので、落ち着いてから保存する */
#define M2R_DONGLE_OS_SAVE_DELAY K_SECONDS(3)
#endif
static struct k_work_delayable os_persist_work;
static struct m2r_os_kp_pressed_entry os_kp_pressed[M2R_OS_KP_MAX_ACTIVE];

static uint8_t profile_count_clamped(void) {
#if IS_ENABLED(CONFIG_ZMK_BLE)
    return (uint8_t)MIN((int)ZMK_BLE_PROFILE_COUNT, M2R_HOST_OS_MAX_PROFILES);
#else
    return 0;
#endif
}

static uint8_t sanitize_slot_val(uint8_t v) {
    return (v <= M2R_HOST_OS_SLOT_MAX) ? v : M2R_HOST_OS_SLOT_AUTO;
}

static uint8_t slot_val_to_active_os(uint8_t v) {
    return (v == M2R_HOST_OS_SLOT_MACOS) ? M2R_HOST_OS_ACTIVE_MACOS : M2R_HOST_OS_ACTIVE_WINDOWS;
}

/* この起動で、無線の相手がドングルか */
static bool dongle_mode(void) {
#if IS_ENABLED(CONFIG_M2R_RF)
    return m2r_rf_active();
#else
    return false;
#endif
}

static enum zmk_transport current_transport(void) {
    enum zmk_transport tr = zmk_endpoint_get_selected().transport;
    return tr == ZMK_TRANSPORT_NONE ? zmk_endpoint_get_preferred_transport() : tr;
}

static void schedule_persist(void) {
    k_work_reschedule(&os_persist_work, K_MSEC(50));
}

static void os_persist_work_cb(struct k_work *work) {
    ARG_UNUSED(work);

    k_mutex_lock(&os_mutex, K_FOREVER);
#if IS_ENABLED(CONFIG_M2R_RF)
    os_state.dongle = dongle_os.manual | dongle_os.last << 2;
#endif
    struct m2r_host_os_persisted snapshot = os_state;
    k_mutex_unlock(&os_mutex);

#if IS_ENABLED(CONFIG_SETTINGS)
    int err = settings_save_one(M2R_HOST_OS_SETTINGS_KEY, &snapshot, sizeof(snapshot));
    if (err == 0) {
        LOG_INF("Saved M2R host OS settings to NVS (usb=%u, flags=0x%02x)", snapshot.usb_os,
                snapshot.flags);
    } else {
        LOG_ERR("Failed to save M2R host OS settings: %d", err);
    }
#else
    ARG_UNUSED(snapshot);
#endif
}

#if IS_ENABLED(CONFIG_SETTINGS)
static int m2r_host_os_settings_set(const char *name, size_t len, settings_read_cb read_cb,
                                    void *cb_arg) {
    ARG_UNUSED(name);
    if (len != sizeof(struct m2r_host_os_persisted)) {
        LOG_WRN("Ignoring M2R host OS settings with unexpected length: %u", (unsigned)len);
        return -EINVAL;
    }

    struct m2r_host_os_persisted loaded;
    int rc = read_cb(cb_arg, &loaded, sizeof(loaded));
    if (rc < 0) {
        return rc;
    }
    if (loaded.version != M2R_HOST_OS_PROTOCOL_VERSION) {
        LOG_WRN("Ignoring M2R host OS settings with unsupported version: %u", loaded.version);
        return -EINVAL;
    }

    loaded.flags &= M2R_HOST_OS_FLAG_MAC_INVERT_SCROLL;
    loaded.usb_os = sanitize_slot_val(loaded.usb_os);
    for (int i = 0; i < M2R_HOST_OS_MAX_PROFILES; i++) {
        loaded.bt_os[i] = sanitize_slot_val(loaded.bt_os[i]);
    }

    k_mutex_lock(&os_mutex, K_FOREVER);
    os_state = loaded;
#if IS_ENABLED(CONFIG_M2R_RF)
    dongle_os.manual = sanitize_slot_val(loaded.dongle & 0x03);
    dongle_os.last = sanitize_slot_val(loaded.dongle >> 2 & 0x03);
#endif
    k_mutex_unlock(&os_mutex);

    LOG_INF("Loaded M2R host OS settings from NVS (usb=%u, flags=0x%02x)", loaded.usb_os,
            loaded.flags);
    return 0;
}

SETTINGS_STATIC_HANDLER_DEFINE(m2r_host_os, M2R_HOST_OS_SETTINGS_KEY, NULL,
                               m2r_host_os_settings_set, NULL, NULL);
#endif

static uint8_t resolve_current_slot_val_locked(void) {
    enum zmk_transport tr = current_transport();

    if (tr == ZMK_TRANSPORT_USB) {
        return os_state.usb_os;
    }
#if IS_ENABLED(CONFIG_M2R_RF)
    if (dongle_mode()) { /* ZMK からは BLE の宛先に見えるが、BT スロットの PC とは限らない */
        return rf_host_os_value(&dongle_os);
    }
#endif

#if IS_ENABLED(CONFIG_ZMK_BLE)
    if (tr == ZMK_TRANSPORT_BLE) {
        int active_idx = zmk_ble_active_profile_index();
        if (active_idx >= 0 && active_idx < M2R_HOST_OS_MAX_PROFILES) {
            return os_state.bt_os[active_idx];
        }
    }
#endif

    return M2R_HOST_OS_SLOT_AUTO;
}

uint8_t m2r_host_os_current(void) {
    k_mutex_lock(&os_mutex, K_FOREVER);
    uint8_t slot_val = resolve_current_slot_val_locked();
    k_mutex_unlock(&os_mutex);
    return slot_val_to_active_os(slot_val);
}

bool m2r_host_os_is_macos(void) {
    return m2r_host_os_current() == M2R_HOST_OS_ACTIVE_MACOS;
}

bool m2r_host_os_mac_invert_scroll(void) {
    k_mutex_lock(&os_mutex, K_FOREVER);
    bool mac = slot_val_to_active_os(resolve_current_slot_val_locked()) == M2R_HOST_OS_ACTIVE_MACOS;
    bool inv = (os_state.flags & M2R_HOST_OS_FLAG_MAC_INVERT_SCROLL) != 0;
    k_mutex_unlock(&os_mutex);
    return mac && inv;
}

void m2r_host_os_reset_bt_slot(uint8_t slot) {
    if (slot >= M2R_HOST_OS_MAX_PROFILES || dongle_mode()) {
        return;
    }
    k_mutex_lock(&os_mutex, K_FOREVER);
    if (os_state.bt_os[slot] != M2R_HOST_OS_SLOT_AUTO) {
        os_state.bt_os[slot] = M2R_HOST_OS_SLOT_AUTO;
        k_mutex_unlock(&os_mutex);
        schedule_persist();
        return;
    }
    k_mutex_unlock(&os_mutex);
}

void m2r_host_os_reset_all_bt_slots(void) {
    if (dongle_mode()) {
        return;
    }
    bool changed = false;
    k_mutex_lock(&os_mutex, K_FOREVER);
    for (int i = 0; i < M2R_HOST_OS_MAX_PROFILES; i++) {
        if (os_state.bt_os[i] != M2R_HOST_OS_SLOT_AUTO) {
            os_state.bt_os[i] = M2R_HOST_OS_SLOT_AUTO;
            changed = true;
        }
    }
    k_mutex_unlock(&os_mutex);
    if (changed) {
        schedule_persist();
    }
}

size_t m2r_host_os_serialize_state(uint8_t *buf, size_t max_len) {
    uint8_t count = profile_count_clamped();
    size_t total = M2R_HOST_OS_HEADER_SIZE + (size_t)count;
#if IS_ENABLED(CONFIG_M2R_RF)
    total += M2R_HOST_OS_DONGLE_SIZE;
#endif
    if (max_len < total) {
        return 0;
    }

    k_mutex_lock(&os_mutex, K_FOREVER);
    buf[0] = M2R_HOST_OS_PROTOCOL_VERSION;
    buf[1] = slot_val_to_active_os(resolve_current_slot_val_locked());
    buf[2] = os_state.flags;
    buf[3] = os_state.usb_os;
    buf[4] = count;
    for (uint8_t i = 0; i < count; i++) {
        buf[5 + i] = os_state.bt_os[i];
    }
#if IS_ENABLED(CONFIG_M2R_RF)
    uint8_t *d = &buf[M2R_HOST_OS_HEADER_SIZE + count];
    d[0] = dongle_mode();
    d[1] = dongle_os.manual;
    d[2] = dongle_os.notified;
    d[3] = dongle_os.guess;
    d[4] = dongle_os.last;
    BUILD_ASSERT(5 + M2R_RF_SLOTS_INFO_LEN == M2R_HOST_OS_DONGLE_SIZE);
    m2r_rf_slots_info(&d[5]);
#endif
    k_mutex_unlock(&os_mutex);

    return total;
}

int m2r_host_os_handle_write(const uint8_t *data, size_t len) {
    if (!data || len < 2) {
        return -EINVAL;
    }

    uint8_t cmd = data[0];
    uint8_t count = profile_count_clamped();

    switch (cmd) {
    case M2R_HOST_OS_CMD_SET_BT_SLOT: {
        if (len < 3) {
            return -EINVAL;
        }
        uint8_t slot = data[1];
        uint8_t val = data[2];
        if (slot >= count || val > M2R_HOST_OS_SLOT_MAX) {
            return -EDOM;
        }
        k_mutex_lock(&os_mutex, K_FOREVER);
        os_state.bt_os[slot] = val;
        k_mutex_unlock(&os_mutex);
        schedule_persist();
        return 0;
    }

    case M2R_HOST_OS_CMD_SET_USB: {
        uint8_t val = data[1];
        if (val > M2R_HOST_OS_SLOT_MAX) {
            return -EDOM;
        }
        k_mutex_lock(&os_mutex, K_FOREVER);
        os_state.usb_os = val;
        k_mutex_unlock(&os_mutex);
        schedule_persist();
        return 0;
    }

    case M2R_HOST_OS_CMD_SET_ACTIVE: {
        uint8_t val = data[1];
        if (val > M2R_HOST_OS_SLOT_MAX) {
            return -EDOM;
        }
        k_mutex_lock(&os_mutex, K_FOREVER);
        if (current_transport() == ZMK_TRANSPORT_USB) {
            os_state.usb_os = val;
        }
#if IS_ENABLED(CONFIG_M2R_RF)
        else if (dongle_mode()) {
            dongle_os.manual = val;
        }
#endif
#if IS_ENABLED(CONFIG_ZMK_BLE)
        else {
            int active_idx = zmk_ble_active_profile_index();
            if (active_idx >= 0 && active_idx < (int)count) {
                os_state.bt_os[active_idx] = val;
            }
        }
#endif
        k_mutex_unlock(&os_mutex);
        schedule_persist();
        return 0;
    }

    case M2R_HOST_OS_CMD_SET_FLAGS: {
        uint8_t flags = data[1] & M2R_HOST_OS_FLAG_MAC_INVERT_SCROLL;
        k_mutex_lock(&os_mutex, K_FOREVER);
        os_state.flags = flags;
        k_mutex_unlock(&os_mutex);
        schedule_persist();
        return 0;
    }

#if IS_ENABLED(CONFIG_M2R_RF)
    case M2R_HOST_OS_CMD_SET_DONGLE: {
        uint8_t val = data[1];
        if (val > M2R_HOST_OS_SLOT_MAX) {
            return -EDOM;
        }
        k_mutex_lock(&os_mutex, K_FOREVER);
        dongle_os.manual = val;
        k_mutex_unlock(&os_mutex);
        schedule_persist();
        return 0;
    }

    case M2R_HOST_OS_CMD_NOTIFY_DONGLE: {
        uint8_t val = data[1];
        if (val != M2R_HOST_OS_SLOT_WINDOWS && val != M2R_HOST_OS_SLOT_MACOS) {
            return -EDOM;
        }
        if (!dongle_mode()) {
            return -ENOTSUP;
        }
        k_mutex_lock(&os_mutex, K_FOREVER);
        bool changed = rf_host_os_notify(&dongle_os, val);
        k_mutex_unlock(&os_mutex);
        if (changed) {
            k_work_schedule(&os_persist_work, M2R_DONGLE_OS_SAVE_DELAY);
        }
        return 0;
    }
#endif

    default:
        return -ENOTSUP;
    }
}

#if IS_ENABLED(CONFIG_M2R_RF)
void m2r_host_os_dongle_report(uint16_t epoch, uint8_t os) {
    k_mutex_lock(&os_mutex, K_FOREVER);
    bool changed = rf_host_os_report(&dongle_os, epoch, sanitize_slot_val(os));
    k_mutex_unlock(&os_mutex);
    if (changed) {
        k_work_schedule(&os_persist_work, M2R_DONGLE_OS_SAVE_DELAY);
    }
}
#endif

#if IS_ENABLED(CONFIG_M2R_RF)
void m2r_host_os_dongle_switch(uint8_t from, uint8_t to) {
    static uint8_t last[RF_SLOTS]; /* 再起動で消える。その後は推定か通知が届くまで、前の番号の値を使う */

    if (from == to || from >= RF_SLOTS || to >= RF_SLOTS) {
        return;
    }
    k_mutex_lock(&os_mutex, K_FOREVER);
    last[from] = dongle_os.last;
    if (last[to]) {
        dongle_os.last = last[to];
    }
    dongle_os.epoch = 0;
    dongle_os.notified = dongle_os.guess = RF_OS_UNKNOWN;
    k_mutex_unlock(&os_mutex);
    k_work_schedule(&os_persist_work, M2R_DONGLE_OS_SAVE_DELAY);
}
#endif

static int m2r_host_os_sys_init(void) {
    k_mutex_init(&os_mutex);
    k_work_init_delayable(&os_persist_work, os_persist_work_cb);
    return 0;
}

SYS_INIT(m2r_host_os_sys_init, POST_KERNEL, CONFIG_KERNEL_INIT_PRIORITY_OBJECTS);

/* ---------- 押下キー追跡ヘルパ (OS 切替を跨いでもキー固着を防止) ---------- */

static int os_kp_press_encoded(uint32_t position, uint32_t win_code, uint32_t mac_code,
                               int64_t timestamp) {
    uint32_t code = m2r_host_os_is_macos() ? mac_code : win_code;
    if (code == 0) {
        return ZMK_BEHAVIOR_OPAQUE;
    }

    k_mutex_lock(&os_mutex, K_FOREVER);
    for (int i = 0; i < M2R_OS_KP_MAX_ACTIVE; i++) {
        if (!os_kp_pressed[i].active) {
            os_kp_pressed[i].active = true;
            os_kp_pressed[i].position = position;
            os_kp_pressed[i].win_code = win_code;
            os_kp_pressed[i].mac_code = mac_code;
            os_kp_pressed[i].sent_code = code;
            break;
        }
    }
    k_mutex_unlock(&os_mutex);

    return raise_zmk_keycode_state_changed_from_encoded(code, true, timestamp);
}

static int os_kp_release_encoded(uint32_t position, uint32_t win_code, uint32_t mac_code,
                                 int64_t timestamp) {
    uint32_t code = 0;

    k_mutex_lock(&os_mutex, K_FOREVER);
    for (int i = 0; i < M2R_OS_KP_MAX_ACTIVE; i++) {
        if (os_kp_pressed[i].active && os_kp_pressed[i].position == position &&
            os_kp_pressed[i].win_code == win_code && os_kp_pressed[i].mac_code == mac_code) {
            code = os_kp_pressed[i].sent_code;
            os_kp_pressed[i].active = false;
            break;
        }
    }
    k_mutex_unlock(&os_mutex);

    if (code == 0) {
        code = m2r_host_os_is_macos() ? mac_code : win_code;
    }
    if (code == 0) {
        return ZMK_BEHAVIOR_OPAQUE;
    }
    return raise_zmk_keycode_state_changed_from_encoded(code, false, timestamp);
}

/* ---------- Behavior 1: m2r,behavior-os-kp (#binding-cells = <2>) ---------- */

#define DT_DRV_COMPAT m2r_behavior_os_kp

#if IS_ENABLED(CONFIG_ZMK_BEHAVIOR_METADATA)
/* これがないと、ZMK が Studio からの &os_kp の書き込みを INVALID_PARAMETERS で拒否する */
static const struct behavior_parameter_value_metadata m2r_os_kp_win_values[] = {
    {.display_name = "Windows", .type = BEHAVIOR_PARAMETER_VALUE_TYPE_HID_USAGE},
};
static const struct behavior_parameter_value_metadata m2r_os_kp_mac_values[] = {
    {.display_name = "macOS", .type = BEHAVIOR_PARAMETER_VALUE_TYPE_HID_USAGE},
};
static const struct behavior_parameter_metadata_set m2r_os_kp_metadata_set = {
    .param1_values = m2r_os_kp_win_values,
    .param1_values_len = ARRAY_SIZE(m2r_os_kp_win_values),
    .param2_values = m2r_os_kp_mac_values,
    .param2_values_len = ARRAY_SIZE(m2r_os_kp_mac_values),
};
static const struct behavior_parameter_metadata m2r_os_kp_metadata = {
    .sets_len = 1,
    .sets = &m2r_os_kp_metadata_set,
};
#endif

static int m2r_os_kp_pressed(struct zmk_behavior_binding *binding,
                             struct zmk_behavior_binding_event event) {
    return os_kp_press_encoded(event.position, binding->param1, binding->param2, event.timestamp);
}

static int m2r_os_kp_released(struct zmk_behavior_binding *binding,
                              struct zmk_behavior_binding_event event) {
    return os_kp_release_encoded(event.position, binding->param1, binding->param2, event.timestamp);
}

static const struct behavior_driver_api m2r_os_kp_driver_api = {
    .binding_pressed = m2r_os_kp_pressed,
    .binding_released = m2r_os_kp_released,
#if IS_ENABLED(CONFIG_ZMK_BEHAVIOR_METADATA)
    .parameter_metadata = &m2r_os_kp_metadata,
#endif
};

#define M2R_OS_KP_INST(n)                                                                          \
    BEHAVIOR_DT_INST_DEFINE(n, NULL, NULL, NULL, NULL, POST_KERNEL,                                \
                            CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &m2r_os_kp_driver_api);

DT_INST_FOREACH_STATUS_OKAY(M2R_OS_KP_INST)

#undef DT_DRV_COMPAT

/* ---------- Behavior 2: m2r,behavior-os-kp-preset (#binding-cells = <0>) ---------- */

#define DT_DRV_COMPAT m2r_behavior_os_kp_preset

struct m2r_os_kp_preset_config {
    uint32_t win_keycode;
    uint32_t mac_keycode;
};

static int m2r_os_kp_preset_pressed(struct zmk_behavior_binding *binding,
                                    struct zmk_behavior_binding_event event) {
    const struct device *dev = zmk_behavior_get_binding(binding->behavior_dev);
    const struct m2r_os_kp_preset_config *cfg = dev->config;
    return os_kp_press_encoded(event.position, cfg->win_keycode, cfg->mac_keycode, event.timestamp);
}

static int m2r_os_kp_preset_released(struct zmk_behavior_binding *binding,
                                     struct zmk_behavior_binding_event event) {
    const struct device *dev = zmk_behavior_get_binding(binding->behavior_dev);
    const struct m2r_os_kp_preset_config *cfg = dev->config;
    return os_kp_release_encoded(event.position, cfg->win_keycode, cfg->mac_keycode,
                                 event.timestamp);
}

static const struct behavior_driver_api m2r_os_kp_preset_driver_api = {
    .binding_pressed = m2r_os_kp_preset_pressed,
    .binding_released = m2r_os_kp_preset_released,
#if IS_ENABLED(CONFIG_ZMK_BEHAVIOR_METADATA)
    /* キーは DT で決まる。lt_desk_gesture(hold-tap)の検証にも使われる */
    .get_parameter_metadata = zmk_behavior_get_empty_param_metadata,
#endif
};

#define M2R_OS_KP_PRESET_INST(n)                                                                   \
    static const struct m2r_os_kp_preset_config m2r_os_kp_preset_cfg_##n = {                       \
        .win_keycode = DT_INST_PROP(n, win_keycode),                                               \
        .mac_keycode = DT_INST_PROP(n, mac_keycode),                                               \
    };                                                                                             \
    BEHAVIOR_DT_INST_DEFINE(n, NULL, NULL, NULL, &m2r_os_kp_preset_cfg_##n, POST_KERNEL,           \
                            CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &m2r_os_kp_preset_driver_api);

DT_INST_FOREACH_STATUS_OKAY(M2R_OS_KP_PRESET_INST)

#undef DT_DRV_COMPAT

/* ---------- Input Processor: m2r,input-processor-os-scroll ---------- */

#if IS_ENABLED(CONFIG_ZMK_POINTING)

#define DT_DRV_COMPAT m2r_input_processor_os_scroll

static int m2r_os_scroll_handle_event(const struct device *dev, struct input_event *event,
                                      uint32_t param1, uint32_t param2,
                                      struct zmk_input_processor_state *state) {
    ARG_UNUSED(dev);
    ARG_UNUSED(param1);
    ARG_UNUSED(param2);
    ARG_UNUSED(state);

    if (event->type == INPUT_EV_REL &&
        (event->code == INPUT_REL_WHEEL || event->code == INPUT_REL_HWHEEL) &&
        m2r_host_os_mac_invert_scroll()) {
        event->value = -event->value;
    }

    return ZMK_INPUT_PROC_CONTINUE;
}

static struct zmk_input_processor_driver_api m2r_os_scroll_driver_api = {
    .handle_event = m2r_os_scroll_handle_event,
};

#define M2R_OS_SCROLL_INST(n)                                                                      \
    DEVICE_DT_INST_DEFINE(n, NULL, NULL, NULL, NULL, POST_KERNEL,                                  \
                          CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &m2r_os_scroll_driver_api);

DT_INST_FOREACH_STATUS_OKAY(M2R_OS_SCROLL_INST)

#undef DT_DRV_COMPAT

#endif /* IS_ENABLED(CONFIG_ZMK_POINTING) */
