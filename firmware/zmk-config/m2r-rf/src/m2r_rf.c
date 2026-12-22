/* モードの保存・起動時の読み込み・復帰操作・ビヘイビア */
#define DT_DRV_COMPAT m2r_behavior_rf

#include "m2r_rf.h"

#include <drivers/behavior.h>
#include <string.h>
#include <zephyr/bluetooth/bluetooth.h>
#include <zephyr/init.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/settings/settings.h>
#include <zephyr/sys/reboot.h>
#include <zephyr/fatal.h>
#include <nrf.h>
#include <zmk/behavior.h>
#include <zmk/event_manager.h>
#include <zmk/events/activity_state_changed.h>
#include <zmk/events/position_state_changed.h>

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

#define CFG_TREE "m2r_rf"
#define CFG_KEY CFG_TREE "/cfg"
#define CFG_VERSION 2

BUILD_ASSERT(sizeof(DT_NODE_FULL_NAME(DT_DRV_INST(0))) <= 9,
             "左右間の BLE で送れるビヘイビア名は 8 文字まで");

struct m2r_rf_cfg m2r_rf_cfg = {.version = CFG_VERSION};
static bool active, probing;

bool m2r_rf_active(void) { return active; }
bool m2r_rf_probing(void) { return probing; }

int m2r_rf_save(void) { return settings_save_one(CFG_KEY, &m2r_rf_cfg, sizeof(m2r_rf_cfg)); }

static void reboot(struct k_work *work) { sys_reboot(SYS_REBOOT_WARM); }
static K_WORK_DELAYABLE_DEFINE(reboot_work, reboot);

void m2r_rf_reboot_in(uint32_t delay_ms) { k_work_schedule(&reboot_work, K_MSEC(delay_ms)); }
bool m2r_rf_rebooting(void) { return k_work_delayable_is_pending(&reboot_work); }

int m2r_rf_save_and_reboot(const struct m2r_rf_cfg *cfg, uint32_t delay_ms) {
    struct m2r_rf_cfg old = m2r_rf_cfg;

    m2r_rf_cfg = *cfg;
    int err = m2r_rf_save();
    if (err) {
        LOG_ERR("無線モードを保存できません (%d)", err);
        m2r_rf_cfg = old;
        return err;
    }
    m2r_rf_reboot_in(delay_ms);
    return 0;
}

static int load(const char *key, size_t len, settings_read_cb read, void *arg, void *param) {
    struct m2r_rf_cfg c;

    if (key && !strcmp(key, "cfg") && len == sizeof(c) &&
        read(arg, &c, sizeof(c)) == sizeof(c) && c.version == CFG_VERSION) {
        m2r_rf_cfg = c;
    }
    return 0;
}

/* ---------- 異常時に BLE へ戻す ----------
 * 2.4GHz モードで停止すると、キー入力も復帰操作も受け付けられなくなる。致命的エラーと、
 * システムワークキュー(キー入力の処理もここで動く)の停止を見つけたら、印を付けて再起動し、
 * 次の起動を BLE にする。GPREGRET はブートローダーが使うので GPREGRET2 を使う */
#define FALLBACK_MAGIC 0xB7
#define PROBE_MAGIC 0xB8
#define STALL_LIMIT_S 8
#define TRIAL_LIMIT K_SECONDS(60)

/* Zephyr の kernel/fatal.c。公開ヘッダーに宣言がない */
FUNC_NORETURN void arch_system_halt(unsigned int reason);

static FUNC_NORETURN void reset_with(uint8_t magic) {
    NRF_POWER->GPREGRET2 = magic;
    __DSB();
    NVIC_SystemReset();
    CODE_UNREACHABLE;
}
static FUNC_NORETURN void fallback_reset(void) { reset_with(FALLBACK_MAGIC); }
void m2r_rf_probe_other(void) { reset_with(PROBE_MAGIC); }

void k_sys_fatal_error_handler(unsigned int reason, const struct arch_esf *esf) {
    if (active) {
        fallback_reset();
    }
    arch_system_halt(reason); /* BLE モードは、これまでと同じく停止する */
}

void m2r_rf_go_ble(uint32_t delay_ms) {
    struct m2r_rf_cfg c = m2r_rf_cfg;

    c.rf = 0;
    c.flags &= ~M2R_RF_TRIAL;
    if (m2r_rf_save_and_reboot(&c, delay_ms)) {
        fallback_reset();
    }
}

static atomic_t beats_missed;
static void beat(struct k_work *work) { atomic_clear(&beats_missed); }
static K_WORK_DEFINE(beat_work, beat);
static void check_stall(struct k_timer *t) {
    if (atomic_inc(&beats_missed) >= STALL_LIMIT_S) {
        fallback_reset();
    }
    k_work_submit(&beat_work);
}
static K_TIMER_DEFINE(stall_timer, check_stall, NULL);

/* 切り替えた直後に 1 度もつながらなければ(右は左ともつながらなければ)、操作なしで BLE に戻る */
static void trial_over(struct k_work *work) {
    if (m2r_rf_cfg.flags & M2R_RF_TRIAL) {
        m2r_rf_go_ble(0);
    }
}
static K_WORK_DELAYABLE_DEFINE(trial_work, trial_over);

void m2r_rf_trial_passed(void) {
    if (m2r_rf_cfg.flags & M2R_RF_TRIAL) {
        k_work_cancel_delayable(&trial_work);
        m2r_rf_cfg.flags &= ~M2R_RF_TRIAL;
        m2r_rf_save();
    }
}

/* Zephyr の host/gatt.c。bt_enable の中で呼ばれる */
void bt_gatt_init(void);

/* BLE の起動(APPLICATION / CONFIG_ZMK_BLE_INIT_PRIORITY)と split transport の選択より前に、
 * モードを決める。main() の settings_load() を待つと間に合わない */
static int m2r_rf_init(void) {
    int err = settings_subsys_init();

    if (!err) {
        err = settings_load_subtree_direct(CFG_TREE, load, NULL);
    }
    if (err) {
        LOG_ERR("無線モードを読めないため BLE で起動します (%d)", err);
    }
    if (NRF_POWER->GPREGRET2 == FALLBACK_MAGIC) {
        NRF_POWER->GPREGRET2 = 0;
        if (!err && m2r_rf_cfg.rf) {
            LOG_ERR("2.4GHz モードで停止したため BLE に戻します");
            m2r_rf_cfg.rf = 0;
            m2r_rf_cfg.flags &= ~M2R_RF_TRIAL;
            m2r_rf_save();
        }
    }
    if (NRF_POWER->GPREGRET2 == PROBE_MAGIC) {
        NRF_POWER->GPREGRET2 = 0;
        probing = true;
    }
    active = !err && (m2r_rf_cfg.rf != 0) != probing && (m2r_rf_cfg.flags & M2R_RF_HAVE_KEY);
    if (active) {
        /* main() の settings_load() は、bt_enable を呼んでいなくても "bt/hash" の後処理を実行し、
         * GATT の遅延ワークを予約する。未初期化のままだと NULL を呼んで全体が停止するので、
         * GATT の表とワークだけは初期化しておく(コントローラーは使わない) */
        bt_gatt_init();
        k_timer_start(&stall_timer, K_SECONDS(1), K_SECONDS(1));
        if (m2r_rf_cfg.flags & M2R_RF_TRIAL) {
            k_work_schedule(&trial_work, TRIAL_LIMIT);
        }
        m2r_rf_link_init(IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL) ? RF_RIGHT : RF_LEFT);
    }
    return 0;
}
SYS_INIT(m2r_rf_init, APPLICATION, 10);
BUILD_ASSERT(CONFIG_ZMK_BLE_INIT_PRIORITY > 10 && CONFIG_KERNEL_INIT_PRIORITY_DEFAULT > 10);

/* 無線は、キーマップなどの設定を読み終えてから始める(BLE と同じ順序) */
static int cfg_set(const char *name, size_t len, settings_read_cb read, void *arg) { return 0; }
static int cfg_loaded(void) {
    if (active) {
        m2r_rf_link_start();
#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
        static bool once;
        if (!once && (m2r_rf_cfg.flags & (M2R_RF_PAIRED | M2R_RF_PAIR_REQ)) != M2R_RF_PAIRED) {
            m2r_rf_link_pair(false);
        }
        once = true;
#endif
    }
    return 0;
}
SETTINGS_STATIC_HANDLER_DEFINE(m2r_rf, CFG_TREE, NULL, cfg_set, cfg_loaded, NULL);

/* 2.4GHz モードでは BLE のコントローラーを動かさない。ホスト側の API は「準備ができていない」を
 * 返すだけになり、ZMK の設定(プロファイルなど)はそのまま読み込まれる */
int __real_bt_enable(bt_ready_cb_t cb);
int __wrap_bt_enable(bt_ready_cb_t cb) { return active ? 0 : __real_bt_enable(cb); }

/* ---------- 復帰操作 ----------
 * 左は Z + X + B、右は N + M + / を 3 秒押し続けると BLE に戻る。受け付けるのは、起動から
 * 6 秒以内か、もう片方とつながっていない間。切り替えキーは左右がそろわないと押せないため。
 * 無線にもう片方の半分にも頼らない。起動時 DFU(上段と中段のキー)とは重ならない */
#define RECOVER_WINDOW_MS 6000
#define RECOVER_HOLD K_SECONDS(3)

#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
static const uint8_t recover_keys[] = {29, 30, 33};
#else
static const uint8_t recover_keys[] = {22, 23, 26};
#endif
static uint8_t recover_held;

static void recover(struct k_work *work) { m2r_rf_go_ble(0); }
static K_WORK_DELAYABLE_DEFINE(recover_work, recover);

static int m2r_rf_listener(const zmk_event_t *eh) {
    if (!active) {
        return ZMK_EV_EVENT_BUBBLE;
    }
    const struct zmk_activity_state_changed *act = as_zmk_activity_state_changed(eh);
    if (act) {
        if (act->state == ZMK_ACTIVITY_SLEEP) {
            m2r_rf_link_stop();
        } else if (act->state == ZMK_ACTIVITY_ACTIVE) {
            m2r_rf_link_start();
        }
        return ZMK_EV_EVENT_BUBBLE;
    }
    const struct zmk_position_state_changed *ev = as_zmk_position_state_changed(eh);
    if (!ev || ev->source != ZMK_POSITION_STATE_CHANGE_SOURCE_LOCAL) {
        return ZMK_EV_EVENT_BUBBLE;
    }
    m2r_rf_link_activity();
    for (int i = 0; i < ARRAY_SIZE(recover_keys); i++) {
        if (ev->position == recover_keys[i]) {
            WRITE_BIT(recover_held, i, ev->state);
            if (recover_held == BIT_MASK(ARRAY_SIZE(recover_keys)) &&
                (k_uptime_get() < RECOVER_WINDOW_MS || m2r_rf_alone())) {
                k_work_schedule(&recover_work, RECOVER_HOLD);
            } else {
                k_work_cancel_delayable(&recover_work);
            }
        }
    }
    return ZMK_EV_EVENT_BUBBLE;
}
ZMK_LISTENER(m2r_rf, m2r_rf_listener);
ZMK_SUBSCRIPTION(m2r_rf, zmk_position_state_changed);
ZMK_SUBSCRIPTION(m2r_rf, zmk_activity_state_changed);

/* ---------- ビヘイビア ---------- */

#if IS_ENABLED(CONFIG_ZMK_BEHAVIOR_METADATA)
static const struct behavior_parameter_value_metadata values[] = {
    {.value = 0, .display_name = "BLE / 2.4GHz", .type = BEHAVIOR_PARAMETER_VALUE_TYPE_VALUE},
    {.value = 1, .display_name = "Pair Dongle", .type = BEHAVIOR_PARAMETER_VALUE_TYPE_VALUE},
};
static const struct behavior_parameter_metadata_set value_set = {
    .param1_values = values,
    .param1_values_len = ARRAY_SIZE(values),
};
static const struct behavior_parameter_metadata metadata = {.sets_len = 1, .sets = &value_set};
#endif

static int pressed(struct zmk_behavior_binding *b, struct zmk_behavior_binding_event ev) {
    return m2r_rf_on_behavior(b->param1, b->param2, ev.position);
}
static int released(struct zmk_behavior_binding *b, struct zmk_behavior_binding_event ev) {
    return ZMK_BEHAVIOR_OPAQUE;
}
static const struct behavior_driver_api api = {
    .binding_pressed = pressed,
    .binding_released = released,
#if IS_ENABLED(CONFIG_ZMK_BEHAVIOR_METADATA)
    .parameter_metadata = &metadata,
#endif
};
BEHAVIOR_DT_INST_DEFINE(0, NULL, NULL, NULL, NULL, POST_KERNEL, CONFIG_KERNEL_INIT_PRIORITY_DEFAULT,
                        &api);
