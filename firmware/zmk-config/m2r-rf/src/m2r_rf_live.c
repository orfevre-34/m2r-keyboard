/* One outstanding Console request. Never wait for radio space on the ZMK workqueue. */
#include <zephyr/kernel.h>
#include <zephyr/sys/byteorder.h>
#include <zephyr/sys/ring_buffer.h>
#include <zmk/endpoints.h>
#include <zmk/event_manager.h>
#include <zmk/events/endpoint_changed.h>
#include <zmk/events/layer_state_changed.h>
#include <zmk/keymap.h>
#include "m2r_rf.h"

extern bool m2r_live_push(const void *data, uint8_t len);
extern int m2r_live_request(uint8_t op, uint8_t *data, uint8_t len, uint8_t *out);
extern bool m2r_game_active(void);
extern uint8_t m2r_switch_target(void);
extern uint8_t m2r_output_flags(void);

void m2r_live_status(void) {
    if (!m2r_rf_active() || !m2r_rf_link_up()) return;
    uint8_t status[] = {1, zmk_keymap_highest_layer_active(), m2r_game_active(),
                        IS_ENABLED(CONFIG_ZMK_STUDIO_RPC) | m2r_output_flags() |
                            (m2r_switch_target() << 6)};
    m2r_rf_link_push(RF_REC_LAYER, status, sizeof(status));
}

static int status_changed(const zmk_event_t *eh) {
    m2r_live_status();
    return ZMK_EV_EVENT_BUBBLE;
}
ZMK_LISTENER(rf_layer, status_changed);
ZMK_SUBSCRIPTION(rf_layer, zmk_layer_state_changed);
ZMK_SUBSCRIPTION(rf_layer, zmk_endpoint_changed);

/* 実際の出力先が変わらないと ZMK はイベントを出さないので、優先の変更はここで知らせる */
int __real_zmk_endpoint_set_preferred_transport(enum zmk_transport transport);
int __wrap_zmk_endpoint_set_preferred_transport(enum zmk_transport transport) {
    int err = __real_zmk_endpoint_set_preferred_transport(transport);
    m2r_live_status();
    return err;
}

int __real_zmk_endpoint_toggle_preferred_transport(void);
int __wrap_zmk_endpoint_toggle_preferred_transport(void) {
    int err = __real_zmk_endpoint_toggle_preferred_transport();
    m2r_live_status();
    return err;
}

static uint8_t response[16384];
#if IS_ENABLED(CONFIG_ZMK_STUDIO_RPC)
#include <zmk/studio/rpc.h>
#define RF_TRANSPORT ((enum zmk_transport)99)
struct zmk_endpoint_instance m2r_rpc_endpoint(void) {
    struct zmk_endpoint_instance ep = zmk_endpoint_get_selected();
    if (m2r_rf_active() && ep.transport != ZMK_TRANSPORT_USB) ep.transport = RF_TRANSPORT;
    return ep;
}

extern const k_tid_t studio_rpc_thread;
static K_SEM_DEFINE(done, 0, 1);
static size_t written;
static void capture(struct ring_buf *buf, size_t added, bool last, void *unused) {
    /* Notifications can be sent on other threads, including during a write. */
    if (k_current_get() != studio_rpc_thread || added > sizeof(response) - written) {
        ring_buf_reset(buf);
        if (k_current_get() != studio_rpc_thread) return;
        written = sizeof(response);
    } else {
        written += ring_buf_get(buf, response + written, added);
    }
    if (last) {
        /* A keymap write can emit a Studio notification on the RPC thread
         * before its own response. Framed field 1 (0x0a) is RequestResponse. */
        if (written >= 2 && response[1] == 0x0a) k_sem_give(&done);
        else written = 0;
    }
}
ZMK_RPC_TRANSPORT(m2r_radio, RF_TRANSPORT, NULL, NULL, NULL, capture);

static int studio(uint8_t *data, size_t len) {
    if (m2r_rpc_endpoint().transport != RF_TRANSPORT || !len) return -EINVAL;
    struct ring_buf *rx = zmk_rpc_get_rx_buf();
    k_sem_reset(&done);
    written = 0;
    int64_t until = k_uptime_get() + 1000;
    while (len) {
        size_t n = ring_buf_put(rx, data, len);
        zmk_rpc_rx_notify();
        data += n;
        len -= n;
        if (k_uptime_get() >= until) return -ETIMEDOUT;
        if (len) k_sleep(K_MSEC(1));
    }
    if (k_sem_take(&done, K_SECONDS(3)) || written == sizeof(response)) return -EIO;
    return written;
}
#endif

/* LE transaction, LE byte offset, op | final bit, up to 23 bytes. */
K_MSGQ_DEFINE(requests, sizeof(struct rf_rec), 12, 4);
void m2r_live_receive(const struct rf_rec *r) { k_msgq_put(&requests, r, K_NO_WAIT); }

static void reply(uint16_t id, int result) {
    uint8_t packet[RF_REC_MAX];
    int size = MAX(result, 0);
    int offset = 0;
    sys_put_le16(id, packet);
    int64_t until = k_uptime_get() + 7000;
    do {
        int n = MIN(size - offset, RF_REC_MAX - 5);
        sys_put_le16(offset, packet + 2);
        packet[4] = result < 0 ? 3 : offset + n == size;
        memcpy(packet + 5, response + offset, n);
        while (!m2r_live_push(packet, n + 5)) {
            if (!m2r_rf_link_up() || k_uptime_get() >= until) return;
            k_sleep(K_MSEC(1));
        }
        offset += n;
    } while (offset < size);
}

static void live_main(void) {
    struct rf_rec r;
    uint8_t data[240], op = 0;
    uint16_t id = 0, used = 0;
    for (;;) {
        k_msgq_get(&requests, &r, K_FOREVER);
        if (r.len < 5) continue;
        uint16_t next = sys_get_le16(r.data), off = sys_get_le16(r.data + 2);
        if (!off) {
            id = next;
            used = 0;
            op = r.data[4] & 0x7f;
        }
        if (!id || next != id || off != used || op != (r.data[4] & 0x7f) ||
            used + r.len - 5 > sizeof(data)) continue;
        memcpy(data + used, r.data + 5, r.len - 5);
        used += r.len - 5;
        if (!(r.data[4] & 0x80)) continue;
        int result = -EINVAL;
#if IS_ENABLED(CONFIG_ZMK_STUDIO_RPC)
        if (op == 6) result = studio(data, used);
#endif
        /* 2.4GHz の間に受け付ける操作は、ドングルの選択と登録(layer_gatt.c の M2R_CMD_USE_DONGLE)だけ */
        if (op <= 5 && used <= 64 && !(op == 1 && used && data[0] != 0x06)) {
            result = m2r_live_request(op, data, used, response);
            if (used && result >= 0) result = 0;
        }
        reply(id, result);
        id = 0;
    }
}
K_THREAD_DEFINE(rf_live, 4096, live_main, NULL, NULL, NULL, 9, 0, 0);
