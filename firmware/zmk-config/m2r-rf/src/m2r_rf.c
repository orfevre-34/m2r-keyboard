/* モードの保存・起動時の読み込み・起動時のキー・ビヘイビア */
#define DT_DRV_COMPAT m2r_behavior_rf

#include "m2r_rf.h"
#include "rf_boot.h"

#include <drivers/behavior.h>
#include <string.h>
#include <zephyr/bluetooth/bluetooth.h>
#include <zephyr/init.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/settings/settings.h>
#include <zephyr/sys/byteorder.h>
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
static uint8_t slot;

bool m2r_rf_active(void) { return active; }
bool m2r_rf_probing(void) { return probing; }

int m2r_rf_save(void) { return settings_save_one(CFG_KEY, &m2r_rf_cfg, sizeof(m2r_rf_cfg)); }

uint8_t m2r_rf_slot(void) { return slot; }

void m2r_rf_use_slot(uint8_t s) {
    slot = s;
    m2r_rf_link_switch();
}

void m2r_rf_current_key(uint8_t key[RF_KEY_LEN]) { rf_slot_key(m2r_rf_cfg.net_key, slot, key); }

void m2r_rf_slots_info(uint8_t out[M2R_RF_SLOTS_INFO_LEN]) {
    uint8_t key[RF_KEY_LEN];

    memset(out, 0, M2R_RF_SLOTS_INFO_LEN);
    out[1] = slot;
    if (!(m2r_rf_cfg.flags & M2R_RF_HAVE_KEY)) {
        return;
    }
    for (uint8_t i = 0; i < RF_SLOTS; i++) {
        WRITE_BIT(out[0], i, m2r_rf_cfg.flags & M2R_RF_SLOT_FLAG(i));
        rf_slot_key(m2r_rf_cfg.net_key, i, key);
        sys_put_le16(rf_key_id(key), &out[2 + 2 * i]);
    }
}

#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
/* いまの番号のドングルと、ペアリングせずにつながるか */
static bool slot_ready(void) {
    return (m2r_rf_cfg.flags & M2R_RF_SLOT_FLAG(m2r_rf_cfg.slot)) &&
           !(m2r_rf_cfg.flags & M2R_RF_PAIR_REQ);
}
#endif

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
 * 2.4GHz モードで停止すると、キー入力も切り替えの操作も受け付けられなくなる。致命的エラーと、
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
#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
    /* 登録できなかった番号を選んだままにしない */
    c.flags &= ~M2R_RF_PAIR_REQ;
    for (uint8_t i = 0; i < RF_SLOTS && !(c.flags & M2R_RF_SLOT_FLAG(c.slot)); i++) {
        c.slot = (c.flags & M2R_RF_SLOT_FLAG(i)) ? i : c.slot;
    }
#endif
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

/* 起動時に押しておくキーの位置(m2r.dtsi の default_transform の順)。処理は後ろの「起動時のキー」 */
#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
#define BOOT_KEY_BLE 6 /* U */
#define BOOT_KEY_RF 5  /* Y */
#else
#define BOOT_KEY_BLE 3 /* R */
#define BOOT_KEY_RF 4  /* T */
#endif
static struct rf_boot boot;

/* Zephyr の host/gatt.c。bt_enable の中で呼ばれる */
void bt_gatt_init(void);

/* BLE の起動(APPLICATION / CONFIG_ZMK_BLE_INIT_PRIORITY)と split transport の選択より前に、
 * モードを決める。main() の settings_load() を待つと間に合わない */
static int m2r_rf_init(void) {
    uint32_t reas = NRF_POWER->RESETREAS;

    /* RESETREAS は消すまで残る。次の起動で区別できるように、読んだら消す(ブートローダーは消さない) */
    NRF_POWER->RESETREAS = reas;
    rf_boot_init(&boot, rf_boot_by_button(reas), BOOT_KEY_BLE, BOOT_KEY_RF);

    int err = settings_subsys_init();

    if (!err) {
        err = settings_load_subtree_direct(CFG_TREE, load, NULL);
    }
    if (err) {
        LOG_ERR("無線モードを読めないため BLE で起動します (%d)", err);
    }
    if (m2r_rf_cfg.slot >= RF_SLOTS) {
        m2r_rf_cfg.slot = 0;
    }
    slot = m2r_rf_cfg.slot;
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
        if (!once && !slot_ready()) {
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

/* ---------- 起動時のキー ----------
 * キーを 1 つ押したままリセットボタンを 1 回押し、約 1 秒押し続けると、接続方法を選べる。
 * Bluetooth は左 R / 右 U、2.4GHz は左 T / 右 Y(物理的な位置)。もう片方や PC とつながって
 * いなくても使える。モードを決めるのは右なので、左だけで選んでも、右が見つからなければ右に合わせる */
static void boot_mode(struct k_work *work) {
    struct m2r_rf_cfg c = m2r_rf_cfg;

    switch (rf_boot_result(&boot, k_uptime_get())) {
    case RF_BOOT_BLE:
        if (active) {
            m2r_rf_go_ble(0);
        }
        break;
    case RF_BOOT_RF:
        /* ドングルと組になっていなければ、Bluetooth のままにする。左が知っているのは鍵の有無だけ */
        if (active || !(c.flags & M2R_RF_HAVE_KEY)) {
            break;
        }
#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
        if (!slot_ready()) {
            break;
        }
#endif
        c.rf = 1;
        c.flags &= ~M2R_RF_TRIAL; /* 自分で選んだので、つながらなくても戻さない */
        m2r_rf_save_and_reboot(&c, 0);
        break;
    default:
        break;
    }
}
static K_WORK_DELAYABLE_DEFINE(boot_work, boot_mode);

static int m2r_rf_listener(const zmk_event_t *eh) {
    const struct zmk_activity_state_changed *act = as_zmk_activity_state_changed(eh);
    if (act && active) {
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
    if (rf_boot_key(&boot, ev->position, ev->state, k_uptime_get())) {
        k_work_schedule(&boot_work, K_MSEC(RF_BOOT_HOLD_MS + 5));
    }
    if (active) {
        m2r_rf_link_activity();
    }
    return ZMK_EV_EVENT_BUBBLE;
}
ZMK_LISTENER(m2r_rf, m2r_rf_listener);
ZMK_SUBSCRIPTION(m2r_rf, zmk_position_state_changed);
ZMK_SUBSCRIPTION(m2r_rf, zmk_activity_state_changed);

/* ---------- ビヘイビア ---------- */

#if IS_ENABLED(CONFIG_ZMK_BEHAVIOR_METADATA)
static const struct behavior_parameter_value_metadata values[] = {
#define VALUE(v, name) {.value = v, .display_name = name, .type = BEHAVIOR_PARAMETER_VALUE_TYPE_VALUE}
    VALUE(M2R_RF_TOGGLE, "BLE / Dongle"), VALUE(M2R_RF_REPAIR, "Pair Dongle"),
    VALUE(M2R_RF_SELECT, "Dongle 1"),     VALUE(M2R_RF_SELECT + 1, "Dongle 2"),
    VALUE(M2R_RF_SELECT + 2, "Dongle 3"), VALUE(M2R_RF_SELECT + 3, "Dongle 4"),
    VALUE(M2R_RF_SELECT + 4, "Dongle 5"),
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
