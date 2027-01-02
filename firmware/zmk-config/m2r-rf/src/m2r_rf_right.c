/* 右: ZMK の split transport(central)、HID レポートの送信、モードの切り替え */
#include "m2r_rf.h"

#include <string.h>
#include <zephyr/bluetooth/conn.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/random/random.h>
#include <zephyr/settings/settings.h>
#include <zmk/battery.h>
#include <zmk/behavior.h>
#include <zmk/ble.h>
#include <zmk/endpoints.h>
#include <zmk/event_manager.h>
#include <zmk/events/battery_state_changed.h>
#include <zmk/events/ble_active_profile_changed.h>
#include <zmk/events/position_state_changed.h>
#include <zmk/hid.h>
#include <zmk/hog.h>
#include <zmk/split/central.h>
#include <zmk/split/transport/central.h>

#include "m2r_rf_cmd.h"
#include "rf_radio.h"
#include "rf_order.h"

extern uint8_t m2r_mode(void);

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

/* ---------- 左の入力(split transport) ---------- */

static uint8_t left_keys[M2R_RF_KEYS_LEN]; /* ZMK へ渡し終えた状態 */
static bool left_linked, enabled;

static int send_command(uint8_t source, struct zmk_split_transport_central_command cmd) {
    if (cmd.type != ZMK_SPLIT_TRANSPORT_CENTRAL_CMD_TYPE_INVOKE_BEHAVIOR) {
        return -ENOTSUP;
    }
    if (!left_linked) {
        return -ENOTCONN;
    }
    struct m2r_rf_cmd c = {
        .param1 = cmd.data.invoke_behavior.param1,
        .param2 = cmd.data.invoke_behavior.param2,
        .position = cmd.data.invoke_behavior.position,
        .source = cmd.data.invoke_behavior.event_source,
        .state = cmd.data.invoke_behavior.state,
    };
    strncpy(c.behavior, cmd.data.invoke_behavior.behavior_dev, sizeof(c.behavior) - 1);
    m2r_rf_link_push(RF_REC_CMD, &c, sizeof(c));
    return 0;
}

static int get_available_source_ids(uint8_t *sources) {
    sources[0] = 0;
    return left_linked ? 1 : 0;
}

static int set_enabled(bool en) {
    enabled = en;
    return 0;
}

static struct zmk_split_transport_status get_status(void) {
    return (struct zmk_split_transport_status){
        .available = m2r_rf_active(),
        .enabled = enabled,
        .connections = left_linked ? ZMK_SPLIT_TRANSPORT_CONNECTIONS_STATUS_ALL_CONNECTED
                                   : ZMK_SPLIT_TRANSPORT_CONNECTIONS_STATUS_DISCONNECTED,
    };
}

static const struct zmk_split_transport_central_api transport_api = {
    .send_command = send_command,
    .get_available_source_ids = get_available_source_ids,
    .set_enabled = set_enabled,
    .get_status = get_status,
};
ZMK_SPLIT_TRANSPORT_CENTRAL_REGISTER(m2r_rf_central, &transport_api, 0);
BUILD_ASSERT(CONFIG_ZMK_SPLIT_BLE_PRIORITY > 0);

static void raise_left(struct zmk_split_transport_peripheral_event ev) {
    zmk_split_transport_central_peripheral_event_handler(&m2r_rf_central, 0, ev);
}

/* 物理スキャンと無線の受信処理はともにシステムワークキューで実行されます。 */
static struct rf_order pending;
static void flush_right(int64_t through) {
    struct rf_local_key key;
    while (rf_order_pop(&pending, through, &key)) {
        raise_zmk_position_state_changed((struct zmk_position_state_changed){
            .source = ZMK_POSITION_STATE_CHANGE_SOURCE_LOCAL, .position = key.pos,
            .state = key.down, .timestamp = k_uptime_get()});
    }
}

static void release_right(struct k_work *work);
static K_WORK_DELAYABLE_DEFINE(order_work, release_right);
static void schedule_right(void) {
    if (pending.count) {
        int64_t wait = pending.keys[0].at + RF_ORDER_MS - k_uptime_get();
        k_work_reschedule(&order_work, K_MSEC(MAX(wait, 0)));
    }
}
static void release_right(struct k_work *work) {
    flush_right(k_uptime_get() - RF_ORDER_MS);
    schedule_right();
}

int m2r_rf_local_key(struct zmk_position_state_changed ev) {
    if (!m2r_rf_active() || !left_linked || m2r_mode() == 1) {
        flush_right(INT64_MAX);
        return raise_zmk_position_state_changed(ev);
    }
    if (pending.count == ARRAY_SIZE(pending.keys)) {
        flush_right(pending.keys[0].at);
    }
    pending.keys[pending.count++] = (struct rf_local_key){ev.timestamp, ev.position, ev.state};
    if (pending.count == 1) {
        schedule_right();
    }
    return 0;
}

static void apply_left_keys(const uint8_t now[M2R_RF_KEYS_LEN]) {
    /* 離した分を先に渡す。1 件のレコードに両方が入るのは、再接続後の同期のときだけ */
    for (int press = 0; press < 2; press++) {
        for (int i = 0; i < M2R_RF_KEYS_LEN * 8; i++) {
            bool is = now[i / 8] & BIT(i % 8), was = left_keys[i / 8] & BIT(i % 8);

            if (is != was && is == press) {
                WRITE_BIT(left_keys[i / 8], i % 8, is);
                raise_left((struct zmk_split_transport_peripheral_event){
                    .type = ZMK_SPLIT_TRANSPORT_PERIPHERAL_EVENT_TYPE_KEY_POSITION_EVENT,
                    .data.key_position_event = {.position = i, .pressed = is},
                });
            }
        }
    }
}

static void left_down(void) {
    static const uint8_t none[M2R_RF_KEYS_LEN];

    flush_right(INT64_MAX);
    left_linked = false;
    apply_left_keys(none);
}

/* 左の打鍵が右に届くまでの時間。1 秒ごとにドングルへ送り、右から先の時間と合わせて読めるようにする */
static struct {
    uint16_t n, max;
    uint32_t sum;
} __packed left_latency;

static void send_latency(struct k_work *work) {
    m2r_rf_link_push(RF_REC_STAT, &left_latency, sizeof(left_latency));
    memset(&left_latency, 0, sizeof(left_latency));
}
static K_WORK_DELAYABLE_DEFINE(latency_work, send_latency);

static void count_latency(const struct rf_rec *r) {
    uint32_t age = r->age + (uint32_t)((rf_now() - r->t) / RF_AGE_UNIT_US);

    left_latency.n++;
    left_latency.sum += age;
    left_latency.max = MAX(left_latency.max, MIN(age, UINT16_MAX));
    k_work_schedule(&latency_work, K_SECONDS(1));
}

/* ---------- HID レポートの送信 ----------
 * endpoints.c には BLE の宛先として見せる。USB ケーブルとの優先順位、宛先が変わったときの
 * キー解放、zmk_endpoint_changed を使う処理(m2r_host_os など)がそのまま動く */

/* 短い途切れで宛先を失うと、押しているキーの状態が消える。ドングルの挿し直しくらいは待つ */
#define READY_GRACE K_SECONDS(3)

static bool usb_ready, shown_ready;

static bool rf_ready(void) { return m2r_rf_link_up() && usb_ready; }

static void show_ready(bool ready) {
    if (ready != shown_ready) {
        shown_ready = ready;
        raise_zmk_ble_active_profile_changed(
            (struct zmk_ble_active_profile_changed){.index = zmk_ble_active_profile_index()});
    }
}
static void grace_over(struct k_work *work) { show_ready(rf_ready()); }
static K_WORK_DELAYABLE_DEFINE(grace_work, grace_over);

static void update_ready(void) {
    if (rf_ready()) {
        k_work_cancel_delayable(&grace_work);
        show_ready(true);
    } else {
        k_work_schedule(&grace_work, READY_GRACE);
    }
}

bool __real_zmk_ble_active_profile_is_connected(void);
bool __wrap_zmk_ble_active_profile_is_connected(void) {
    return m2r_rf_active() ? shown_ready : __real_zmk_ble_active_profile_is_connected();
}

int __real_zmk_hog_send_keyboard_report(struct zmk_hid_keyboard_report_body *body);
int __wrap_zmk_hog_send_keyboard_report(struct zmk_hid_keyboard_report_body *body) {
    if (!m2r_rf_active()) {
        return __real_zmk_hog_send_keyboard_report(body);
    }
    m2r_rf_link_push(RF_REC_KBD, body, sizeof(*body));
    return 0;
}

int __real_zmk_hog_send_consumer_report(struct zmk_hid_consumer_report_body *body);
int __wrap_zmk_hog_send_consumer_report(struct zmk_hid_consumer_report_body *body) {
    if (!m2r_rf_active()) {
        return __real_zmk_hog_send_consumer_report(body);
    }
    m2r_rf_link_push(RF_REC_CONSUMER, body, sizeof(*body));
    return 0;
}

int __real_zmk_hog_send_mouse_report(struct zmk_hid_mouse_report_body *body);
int __wrap_zmk_hog_send_mouse_report(struct zmk_hid_mouse_report_body *body) {
    if (!m2r_rf_active()) {
        return __real_zmk_hog_send_mouse_report(body);
    }
    m2r_rf_link_push(RF_REC_MOUSE, body, sizeof(*body));
    return 0;
}

/* ドングルの HID 記述子(dongle/src/main.c)と合っていること */
BUILD_ASSERT(sizeof(struct zmk_hid_keyboard_report_body) == 8);
BUILD_ASSERT(sizeof(struct zmk_hid_consumer_report_body) == 12);
BUILD_ASSERT(sizeof(struct zmk_hid_mouse_report_body) == sizeof(struct rf_mouse));

static void send_hid_state(void) {
    if (zmk_endpoint_get_selected().transport == ZMK_TRANSPORT_BLE) {
        struct rf_mouse m = {.buttons = zmk_hid_get_mouse_report()->body.buttons};

        zmk_endpoint_send_report(HID_USAGE_KEY);
        zmk_endpoint_send_report(HID_USAGE_CONSUMER);
        m2r_rf_link_push(RF_REC_MOUSE, &m, sizeof(m));
    }
}

/* 右の電池残量をドングルへ知らせる(M2R Console が表示する) */
static void send_battery(void) {
    uint8_t level = zmk_battery_state_of_charge();

    m2r_rf_link_push(RF_REC_BATTERY, &level, 1);
}
static int battery_listener(const zmk_event_t *eh) {
    if (m2r_rf_active() && as_zmk_battery_state_changed(eh)) {
        send_battery();
    }
    return ZMK_EV_EVENT_BUBBLE;
}
ZMK_LISTENER(m2r_rf_battery, battery_listener);
ZMK_SUBSCRIPTION(m2r_rf_battery, zmk_battery_state_changed);

/* 2.4GHz モードでは BLE のホスト側が動いていないので、ボンドを消すと ZMK の記録とだけ食い違う */
void __real_zmk_ble_clear_bonds(void);
void __wrap_zmk_ble_clear_bonds(void) {
    if (!m2r_rf_active()) {
        __real_zmk_ble_clear_bonds();
    }
}
void __real_zmk_ble_clear_all_bonds(void);
void __wrap_zmk_ble_clear_all_bonds(void) {
    if (!m2r_rf_active()) {
        __real_zmk_ble_clear_all_bonds();
    }
}
int __real_zmk_ble_prof_disconnect(uint8_t index);
int __wrap_zmk_ble_prof_disconnect(uint8_t index) {
    return m2r_rf_active() ? -ENOTCONN : __real_zmk_ble_prof_disconnect(index);
}

/* ---------- モードの切り替え ---------- */

extern void m2r_live_status(void);
extern void m2r_switch_start(uint8_t target);

static void go_ble(struct k_work *work) {
    zmk_endpoint_clear_reports();
    m2r_rf_go_ble(100);
}
static K_WORK_DELAYABLE_DEFINE(go_ble_work, go_ble);

static void find_left(struct bt_conn *conn, void *arg) {
    struct bt_conn_info info;

    if (bt_conn_get_info(conn, &info) == 0 && info.role == BT_CONN_ROLE_CENTRAL &&
        info.state == BT_CONN_STATE_CONNECTED) {
        *(bt_security_t *)arg = bt_conn_get_security(conn);
    }
}
static bt_security_t left_security(void) {
    bt_security_t level = 0;

    bt_conn_foreach(BT_CONN_TYPE_LE, find_left, &level);
    return level;
}

static struct m2r_rf_cfg next_cfg;
static int64_t switch_deadline;

/* 鍵を渡した後に左が切断したか。左は鍵を保存すると自分から切断して再起動する。切断の通知が
 * 届かず時間切れ(4 秒)になることもあるので、理由は問わない。左が受け取っていなかった場合は、
 * 左の追従か、右の 60 秒の時間切れでそろう */
static bool left_accepted;

static void on_disconnected(struct bt_conn *conn, uint8_t reason) {
    struct bt_conn_info info;

    if (bt_conn_get_info(conn, &info) == 0 && info.role == BT_CONN_ROLE_CENTRAL) {
        left_accepted = true;
    }
}
BT_CONN_CB_DEFINE(m2r_rf_conn_cb) = {.disconnected = on_disconnected};

static void wait_left(struct k_work *work) {
    if (left_accepted) {
        zmk_endpoint_clear_reports();
        if (m2r_rf_save_and_reboot(&next_cfg, 150)) m2r_switch_start(0);
    } else if (k_uptime_get() < switch_deadline) {
        k_work_schedule(k_work_delayable_from_work(work), K_MSEC(50));
    } else {
        m2r_switch_start(0);
        LOG_ERR("左が応答しないため、BLE のままにします");
    }
}
static K_WORK_DELAYABLE_DEFINE(wait_left_work, wait_left);

static int go_rf(uint8_t slot, bool pair) {
    uint32_t k[4];

    if (left_security() < BT_SECURITY_L2) {
        LOG_WRN("左と暗号化した接続がないため、切り替えません");
        return -ENOTCONN;
    }
    if (k_work_delayable_is_pending(&wait_left_work)) {
        return -EBUSY;
    }
    next_cfg = m2r_rf_cfg;
    next_cfg.rf = 1;
    next_cfg.slot = slot;
    next_cfg.flags = (next_cfg.flags & ~M2R_RF_PAIR_REQ) | M2R_RF_TRIAL;
    /* 登録がすべて消えていれば鍵も作り直す。なくしたドングルを使えなくするため */
    if (!(next_cfg.flags & M2R_RF_HAVE_KEY) ||
        !(next_cfg.flags & (M2R_RF_PAIRED | M2R_RF_SLOTS_MASK))) {
        int err = sys_csrand_get(next_cfg.net_key, sizeof(next_cfg.net_key));
        if (err) {
            return err;
        }
        next_cfg.flags = M2R_RF_HAVE_KEY | M2R_RF_TRIAL;
    }
    if (pair) {
        next_cfg.flags |= M2R_RF_PAIR_REQ;
    }
    memcpy(k, next_cfg.net_key, sizeof(k));

    left_accepted = false;
    const uint32_t step[3][2] = {
        {k[0], k[1]},
        {k[2], k[3]},
        {m2r_rf_key_check(k), M2R_RF_SLOT_INFO(next_cfg.flags | M2R_RF_SLOT_FLAG(slot), slot)},
    };
    for (int i = 0; i < 3; i++) {
        struct zmk_behavior_binding b = {
            .behavior_dev = DEVICE_DT_NAME(DT_INST(0, m2r_behavior_rf)),
            .param1 = step[i][0],
            .param2 = step[i][1],
        };
        struct zmk_behavior_binding_event ev = {.position = M2R_RF_STEP_KEY0 + i,
                                                .timestamp = k_uptime_get()};
        int err = zmk_split_central_invoke_behavior(0, &b, ev, true);
        if (err) {
            return err;
        }
    }
    m2r_switch_start(1);
    switch_deadline = k_uptime_get() + 8000;
    k_work_schedule(&wait_left_work, K_MSEC(50));
    return 0;
}

/* ---------- ドングルの選択 ----------
 * 2.4GHz の間に別の番号を選ぶと、再起動せずにそのドングルへ移る。登録していない番号なら、その番号で
 * ペアリングを始め、20 秒で相手が見つからなければ元のドングルへ戻る */

extern void m2r_host_os_dongle_switch(uint8_t from, uint8_t to);

static uint8_t slot_target;
static bool slot_pair;
static int64_t slot_deadline;

static void use_slot(uint8_t slot) {
    m2r_host_os_dongle_switch(m2r_rf_slot(), slot);
    m2r_rf_use_slot(slot);
}

static void pair_over(struct k_work *work) {
    if (m2r_rf_slot() != m2r_rf_cfg.slot) {
        use_slot(m2r_rf_cfg.slot);
    }
}
static K_WORK_DELAYABLE_DEFINE(pair_over_work, pair_over);

static void move_slot(struct k_work *work) {
    /* キーの解放と左への指示を、いまのドングルが受け取るまで待つ */
    if (!m2r_rf_link_idle() && k_uptime_get() < slot_deadline) {
        k_work_schedule(k_work_delayable_from_work(work), K_MSEC(5));
        return;
    }
    use_slot(slot_target);
    if (!slot_pair) {
        m2r_rf_cfg.slot = slot_target;
        m2r_rf_save();
    } else {
        m2r_rf_link_pair(true);
        k_work_reschedule(&pair_over_work, K_SECONDS(21));
    }
}
static K_WORK_DELAYABLE_DEFINE(move_slot_work, move_slot);

static int select_slot(uint8_t slot, bool pair) {
    if (k_work_delayable_is_pending(&move_slot_work)) {
        return -EBUSY;
    }
    if (slot == m2r_rf_slot()) {
        if (pair) {
            m2r_rf_link_pair(true);
        }
        return 0;
    }
    k_work_cancel_delayable(&pair_over_work);
    slot_target = slot;
    slot_pair = pair || !(m2r_rf_cfg.flags & M2R_RF_SLOT_FLAG(slot));
    zmk_endpoint_clear_reports();
    if (left_linked) {
        struct m2r_rf_cmd c = {
            .param1 = M2R_RF_SLOT_INFO(m2r_rf_cfg.flags | M2R_RF_SLOT_FLAG(slot), slot),
            .position = M2R_RF_STEP_SLOT,
            .state = 1,
        };
        strncpy(c.behavior, DEVICE_DT_NAME(DT_INST(0, m2r_behavior_rf)), sizeof(c.behavior) - 1);
        m2r_rf_link_push(RF_REC_CMD, &c, sizeof(c));
    }
    slot_deadline = k_uptime_get() + 200;
    k_work_schedule(&move_slot_work, K_MSEC(5));
    return 0;
}

static int leave_rf(void) {
    m2r_switch_start(2);
    m2r_live_status();
    m2r_rf_link_push(RF_REC_MODE_BLE, NULL, 0);
    k_work_schedule(&go_ble_work, K_SECONDS(2)); /* 左の返事がなくても右は戻る */
    return 0;
}

/* behavior_bt.c の BT_SEL が呼ぶ(CMakeLists.txt で差し替える)。2.4GHz の間は、その接続先の BLE へ戻る */
int m2r_bt_select(uint8_t index) {
    int err = zmk_ble_prof_select(index);

    if (err || !m2r_rf_active()) {
        return err;
    }
    /* ZMK は 60 秒後に保存する。その前に再起動するので、ここで保存する */
    err = settings_save_one("ble/active_profile", &index, sizeof(index));
    if (err) {
        LOG_ERR("Bluetooth の接続先を保存できません (%d)", err);
    }
    return leave_rf();
}

static int remove_slot(uint8_t slot) {
    if (m2r_rf_active() && (slot == m2r_rf_slot() || slot == m2r_rf_cfg.slot)) {
        return -EBUSY;
    }
    m2r_rf_cfg.flags &= ~M2R_RF_SLOT_FLAG(slot);
    return m2r_rf_save();
}

int m2r_rf_on_behavior(uint32_t param1, uint32_t param2, uint32_t position) {
    if (param1 == M2R_RF_TOGGLE) {
        return m2r_rf_active() ? leave_rf() : go_rf(m2r_rf_cfg.slot, false);
    }
    uint32_t base = param1 >= M2R_RF_REMOVE ? M2R_RF_REMOVE
                    : param1 >= M2R_RF_ADD  ? M2R_RF_ADD
                                            : M2R_RF_SELECT;
    uint8_t slot = param1 == M2R_RF_REPAIR ? m2r_rf_slot() : MIN(param1 - base, RF_SLOTS);
    bool pair = param1 == M2R_RF_REPAIR || base == M2R_RF_ADD;

    if (slot >= RF_SLOTS) {
        return -EINVAL;
    }
    if (base == M2R_RF_REMOVE) {
        return remove_slot(slot);
    }
    return m2r_rf_active() ? select_slot(slot, pair) : go_rf(slot, pair);
}

/* ---------- 無線からの通知 ---------- */

extern void m2r_live_receive(const struct rf_rec *r);
extern void m2r_host_os_dongle_report(uint16_t epoch, uint8_t os);

static void apply_host(void) {
    struct rf_host h = m2r_rf_link_host();

    if (h.epoch) {
        m2r_host_os_dongle_report(h.epoch, h.os);
    }
}

static void on_record(const struct rf_rec *r) {
    switch (r->type) {
    case RF_REC_LIVE:
        m2r_live_receive(r);
        break;
    case RF_REC_HOST:
        apply_host();
        break;
    case RF_REC_LEFT_LINK:
        if (r->data[0]) {
            left_linked = true;
            m2r_rf_trial_passed();
        } else {
            left_down();
        }
        break;
    case RF_REC_KEYS:
        if (r->len == M2R_RF_KEYS_LEN) {
            if (memcmp(left_keys, r->data, sizeof(left_keys))) {
                /* 左の送信時刻より前の右の打鍵だけを先に処理します。 */
                flush_right(rf_left_time(r->t, r->age));
            }
            count_latency(r);
            apply_left_keys(r->data);
        }
        break;
    case RF_REC_BATTERY:
        raise_left((struct zmk_split_transport_peripheral_event){
            .type = ZMK_SPLIT_TRANSPORT_PERIPHERAL_EVENT_TYPE_BATTERY_EVENT,
            .data.battery_event = {.level = r->data[0]},
        });
        break;
    case RF_REC_SENSOR: {
        struct rf_sensor s;

        memcpy(&s, r->data, sizeof(s));
        raise_left((struct zmk_split_transport_peripheral_event){
            .type = ZMK_SPLIT_TRANSPORT_PERIPHERAL_EVENT_TYPE_SENSOR_EVENT,
            .data.sensor_event = {.sensor_index = s.index,
                                  .channel_data = {.channel = s.channel,
                                                   .value = {.val1 = s.v[0], .val2 = s.v[1]}}},
        });
        break;
    }
    case RF_REC_MODE_BLE:
        if (k_work_delayable_is_pending(&go_ble_work)) {
            k_work_reschedule(&go_ble_work, K_NO_WAIT);
        }
        break;
    }
}

static void slot_paired(void) {
    k_work_cancel_delayable(&pair_over_work);
    m2r_rf_cfg.slot = m2r_rf_slot();
    m2r_rf_cfg.flags |= M2R_RF_SLOT_FLAG(m2r_rf_cfg.slot);
    m2r_rf_cfg.flags &= ~M2R_RF_PAIR_REQ;
    m2r_rf_save();
}

void m2r_rf_on_event(const struct m2r_rf_event *ev) {
    switch (ev->type) {
    case M2R_RF_EV_LINK:
        if (ev->on) {
            /* 登録中の番号でつながったのは、ドングルがその鍵を持っているから。完了の返信
             * (PAIR_OK)を受け取れなくても登録済みにする。移る前の通知は link_up で除く */
            if (m2r_rf_slot() != m2r_rf_cfg.slot && m2r_rf_link_up()) {
                m2r_rf_link_pair_cancel();
                slot_paired();
            }
            send_battery();
            send_hid_state();
            m2r_live_status();
        } else {
            usb_ready = false;
            left_down();
        }
        update_ready();
        break;
    case M2R_RF_EV_USB:
        usb_ready = ev->on;
        update_ready();
        break;
    case M2R_RF_EV_RECORD:
        on_record(&ev->rec);
        break;
    case M2R_RF_EV_PAIRED:
        slot_paired();
        break;
    }
}

void m2r_rf_on_overflow(void) {
    uint8_t keys[M2R_RF_KEYS_LEN];

    m2r_rf_link_latest(keys, sizeof(keys), &left_linked, &usb_ready);
    if (left_linked) {
        m2r_rf_trial_passed();
    }
    flush_right(INT64_MAX);
    apply_left_keys(keys);
    apply_host();
    update_ready();
}
