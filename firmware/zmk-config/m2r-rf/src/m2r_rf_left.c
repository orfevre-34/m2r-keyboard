/* 左: ZMK の split transport(peripheral)と、右からの鍵の受け取り */
#include "m2r_rf.h"

#include <string.h>
#include <zephyr/bluetooth/conn.h>
#include <zephyr/bluetooth/hci.h>
#include <zephyr/init.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zmk/battery.h>
#include <zmk/behavior.h>
#include <zmk/event_manager.h>
#include <zmk/events/position_state_changed.h>
#include <zmk/events/split_peripheral_status_changed.h>
#include <zmk/split/transport/peripheral.h>

#include "m2r_rf_cmd.h"

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

/* ---------- 送信 ---------- */

static uint8_t keys[M2R_RF_KEYS_LEN];
static bool enabled;

static int report_event(const struct zmk_split_transport_peripheral_event *ev) {
    switch (ev->type) {
    case ZMK_SPLIT_TRANSPORT_PERIPHERAL_EVENT_TYPE_KEY_POSITION_EVENT: {
        static const uint8_t none[sizeof(keys)];
        uint8_t pos = ev->data.key_position_event.position;

        if (pos >= sizeof(keys) * 8) {
            return -EINVAL;
        }
        WRITE_BIT(keys[pos / 8], pos % 8, ev->data.key_position_event.pressed);
        m2r_rf_link_held(memcmp(keys, none, sizeof(keys)) != 0);
        m2r_rf_link_push(RF_REC_KEYS, keys, sizeof(keys));
        return 0;
    }
    case ZMK_SPLIT_TRANSPORT_PERIPHERAL_EVENT_TYPE_SENSOR_EVENT: {
        struct rf_sensor s = {
            .index = ev->data.sensor_event.sensor_index,
            .channel = ev->data.sensor_event.channel_data.channel,
            .v = {ev->data.sensor_event.channel_data.value.val1,
                  ev->data.sensor_event.channel_data.value.val2},
        };
        m2r_rf_link_push(RF_REC_SENSOR, &s, sizeof(s));
        return 0;
    }
    case ZMK_SPLIT_TRANSPORT_PERIPHERAL_EVENT_TYPE_BATTERY_EVENT:
        m2r_rf_link_push(RF_REC_BATTERY, &ev->data.battery_event.level, 1);
        return 0;
    default:
        return -ENOTSUP;
    }
}

static int set_enabled(bool en) {
    enabled = en;
    return 0;
}

static struct zmk_split_transport_status get_status(void) {
    return (struct zmk_split_transport_status){
        .available = m2r_rf_active(),
        .enabled = enabled,
        .connections = m2r_rf_link_up() ? ZMK_SPLIT_TRANSPORT_CONNECTIONS_STATUS_ALL_CONNECTED
                                        : ZMK_SPLIT_TRANSPORT_CONNECTIONS_STATUS_DISCONNECTED,
    };
}

static const struct zmk_split_transport_peripheral_api transport_api = {
    .report_event = report_event,
    .set_enabled = set_enabled,
    .get_status = get_status,
};
/* BLE(優先度 1)より先に選ばれる。BLE モードでは available が false なので選ばれない */
ZMK_SPLIT_TRANSPORT_PERIPHERAL_REGISTER(m2r_rf_peripheral, &transport_api, 0);
BUILD_ASSERT(CONFIG_ZMK_SPLIT_BLE_PRIORITY > 0);

bool zmk_split_bt_peripheral_is_connected(void);
bool __real_zmk_split_bt_peripheral_is_connected(void);
bool __wrap_zmk_split_bt_peripheral_is_connected(void) {
    return m2r_rf_active() ? m2r_rf_link_up() : __real_zmk_split_bt_peripheral_is_connected();
}

/* ---------- 受信 ---------- */

static void send_state(void) {
    uint8_t battery = zmk_battery_state_of_charge();

    m2r_rf_link_push(RF_REC_BATTERY, &battery, 1);
    m2r_rf_link_push(RF_REC_KEYS, keys, sizeof(keys));
}

static void run_command(const struct rf_rec *r) {
    struct m2r_rf_cmd c;

    if (r->len != sizeof(c)) {
        return;
    }
    memcpy(&c, r->data, sizeof(c));
    struct zmk_split_transport_central_command cmd = {
        .type = ZMK_SPLIT_TRANSPORT_CENTRAL_CMD_TYPE_INVOKE_BEHAVIOR,
        .data.invoke_behavior = {.param1 = c.param1,
                                 .param2 = c.param2,
                                 .position = c.position,
                                 .event_source = c.source,
                                 .state = c.state},
    };
    memcpy(cmd.data.invoke_behavior.behavior_dev, c.behavior, sizeof(c.behavior) - 1);
    zmk_split_transport_peripheral_command_handler(&m2r_rf_peripheral, cmd);
}

void m2r_rf_on_event(const struct m2r_rf_event *ev) {
    static bool was_up;

    if (ev->type == M2R_RF_EV_LINK) {
        if (ev->on) {
            m2r_rf_trial_passed();
            send_state();
        }
        if (ev->on != was_up) {
            was_up = ev->on;
            raise_zmk_split_peripheral_status_changed(
                (struct zmk_split_peripheral_status_changed){.connected = ev->on});
        }
    } else if (ev->type == M2R_RF_EV_RECORD && ev->rec.type == RF_REC_CMD) {
        run_command(&ev->rec);
    } else if (ev->type == M2R_RF_EV_RECORD && ev->rec.type == RF_REC_MODE_BLE) {
        m2r_rf_go_ble(300);
        m2r_rf_link_push(RF_REC_MODE_BLE, NULL, 0); /* 再起動の前に、受け取ったことを返す */
    }
}

void m2r_rf_on_overflow(void) { send_state(); }

/* ---------- 右への追従 ----------
 * モードを決めるのは右だけ。左は、右が見つからない状態で打鍵があると、もう一方のモードで起動し直して
 * 右を探す。見つかればそのモードを保存し、見つからなければ元のモードに戻る。
 * 打鍵がなければ探さないので、右の電源が切れていても電池を使い続けない */
#define LOST_RF_MS 8000 /* 切り替えでは右が数秒遅れて来ることがある */
#define LOST_BLE_MS 10000 /* BLE は通常の再接続にも数秒かかる */
#define PROBE_MS 10000
#define TOUCH_MS 30000

static int64_t last_seen, last_touch = -TOUCH_MS;
static uint64_t held_keys;

/* 右が別のドングルへ移ったのに指示を受け取れなかったときは、登録済みのドングルを順に試す。
 * ドングルが 1 台なら何もしない */
#define SLOT_LOST_MS 1500
#define SLOT_TRY_MS 300   /* つながらない番号に留まる時間 */
#define SLOT_PEER_MS 1000 /* つながったドングルに右が来るのを待つ時間 */

static void next_slot(struct k_work *work);
static K_WORK_DELAYABLE_DEFINE(slot_work, next_slot);
static int64_t slot_since;

static bool right_found(void) {
    return m2r_rf_active() ? m2r_rf_link_peer() : zmk_split_bt_peripheral_is_connected();
}

static bool slot_known(uint8_t slot) {
    return slot == 0 || (m2r_rf_cfg.flags & M2R_RF_SLOT_FLAG(slot));
}

static void next_slot(struct k_work *work) {
    int64_t now = k_uptime_get();
    uint8_t slot = m2r_rf_slot();

    if (m2r_rf_rebooting()) {
        return;
    }
    k_work_schedule(&slot_work, K_MSEC(100));
    if (right_found()) {
        slot_since = now;
        if (m2r_rf_cfg.slot != slot) {
            m2r_rf_cfg.slot = slot;
            m2r_rf_save();
        }
        return;
    }
    if (!(m2r_rf_cfg.flags & M2R_RF_SLOTS_MASK) || now - last_touch > TOUCH_MS ||
        now - last_seen < SLOT_LOST_MS ||
        now - slot_since < (m2r_rf_link_up() ? SLOT_PEER_MS : SLOT_TRY_MS)) {
        return;
    }
    do {
        slot = (slot + 1) % RF_SLOTS;
    } while (!slot_known(slot));
    slot_since = now;
    m2r_rf_use_slot(slot);
}

/* 指示の受領を返してから移る。先に移ると指示がドングルに残り、数秒以内に戻ったときに再び届く。
 * 2 台の両方に残ると、左が往復し続ける */
static uint8_t slot_target;
static int64_t slot_deadline;

static void move_slot(struct k_work *work) {
    if (!m2r_rf_link_acked() && k_uptime_get() < slot_deadline) {
        k_work_schedule(k_work_delayable_from_work(work), K_MSEC(2));
        return;
    }
    slot_since = last_seen = k_uptime_get();
    m2r_rf_use_slot(slot_target);
}
static K_WORK_DELAYABLE_DEFINE(move_slot_work, move_slot);

static void set_slot(uint32_t info) {
    uint8_t slot = info & 7;

    if (slot >= RF_SLOTS) {
        return;
    }
    m2r_rf_cfg.flags = (m2r_rf_cfg.flags & ~M2R_RF_SLOTS_MASK) | (info & M2R_RF_SLOTS_MASK);
    m2r_rf_save(); /* 番号は、右が見つかってから保存する */
    slot_target = slot;
    slot_since = last_seen = k_uptime_get();
    slot_deadline = last_seen + 200;
    k_work_reschedule(&move_slot_work, K_MSEC(2));
}

static void follow(struct k_work *work) {
    int64_t now = k_uptime_get(), lost;
    uint8_t mode = m2r_rf_active();

    if (m2r_rf_rebooting()) {
        return; /* 次のモードは保存済み。切れる前の接続を見て上書きしない */
    }
    k_work_schedule(k_work_delayable_from_work(work), K_SECONDS(1));
    if (right_found()) {
        last_seen = now;
        if (m2r_rf_probing() && m2r_rf_cfg.rf != mode) {
            m2r_rf_cfg.rf = mode;
            m2r_rf_cfg.flags &= ~M2R_RF_TRIAL;
            m2r_rf_save();
        }
        return;
    }
    lost = now - last_seen;
    if (m2r_rf_probing() && m2r_rf_cfg.rf != mode) {
        if (lost > PROBE_MS) {
            m2r_rf_reboot_in(0); /* 見つからないので、保存済みのモードに戻る */
        }
        return;
    }
    /* 押している間は再起動しない */
    if ((m2r_rf_cfg.flags & M2R_RF_HAVE_KEY) && !held_keys && now - last_touch < TOUCH_MS &&
        lost > (mode ? LOST_RF_MS : LOST_BLE_MS)) {
        m2r_rf_probe_other();
    }
}
static K_WORK_DELAYABLE_DEFINE(follow_work, follow);

static int follow_init(void) {
    k_work_schedule(&follow_work, K_SECONDS(1));
    if (m2r_rf_active()) {
        k_work_schedule(&slot_work, K_SECONDS(1));
    }
    return 0;
}
SYS_INIT(follow_init, APPLICATION, 99);

static int follow_listener(const zmk_event_t *eh) {
    const struct zmk_position_state_changed *ev = as_zmk_position_state_changed(eh);

    if (ev && ev->source == ZMK_POSITION_STATE_CHANGE_SOURCE_LOCAL && ev->position < 64) {
        last_touch = k_uptime_get();
        if (ev->state) {
            held_keys |= BIT64(ev->position);
        } else {
            held_keys &= ~BIT64(ev->position);
        }
    }
    return ZMK_EV_EVENT_BUBBLE;
}
ZMK_LISTENER(m2r_rf_follow, follow_listener);
ZMK_SUBSCRIPTION(m2r_rf_follow, zmk_position_state_changed);

/* ---------- BLE で右から鍵を受け取る ---------- */

static void disconnect(struct bt_conn *conn, void *arg) {
    bt_conn_disconnect(conn, BT_HCI_ERR_REMOTE_USER_TERM_CONN);
}

/* 鍵を書く characteristic は暗号化した接続でしか受け付けない(BT_GATT_PERM_WRITE_ENCRYPT)ので、
 * ここに届いた鍵は平文では流れていない */
int m2r_rf_on_behavior(uint32_t param1, uint32_t param2, uint32_t step) {
    static uint32_t part[4];
    static uint8_t have;

    if (m2r_rf_active()) {
        if (step != M2R_RF_STEP_SLOT) {
            return -EBUSY;
        }
        set_slot(param1);
        return 0;
    }
    if (step == M2R_RF_STEP_KEY0 || step == M2R_RF_STEP_KEY1) {
        int i = step == M2R_RF_STEP_KEY0 ? 0 : 2;

        part[i] = param1;
        part[i + 1] = param2;
        have = i ? have | 2 : 1;
        return 0;
    }
    if (step != M2R_RF_STEP_COMMIT || have != 3 || param1 != m2r_rf_key_check(part)) {
        have = 0;
        return -EINVAL;
    }
    struct m2r_rf_cfg c = m2r_rf_cfg;

    c.rf = 1;
    c.flags = M2R_RF_HAVE_KEY | M2R_RF_TRIAL | (param2 & M2R_RF_SLOTS_MASK);
    c.slot = (param2 & 7) < RF_SLOTS ? param2 & 7 : 0;
    memcpy(c.net_key, part, sizeof(c.net_key));
    memset(part, 0, sizeof(part));
    have = 0;
    int err = m2r_rf_save_and_reboot(&c, 1000); /* 切断の通知が届くまで待つ */
    if (err == 0) {
        /* 切断が、右への「受け取った」の合図になる */
        bt_conn_foreach(BT_CONN_TYPE_LE, disconnect, NULL);
    }
    return err;
}
