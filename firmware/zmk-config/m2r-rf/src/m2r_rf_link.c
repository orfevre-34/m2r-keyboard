/*
 * 左右の無線の実行部。状態機械(core/rf_ptx.c)が決めた時刻に HFXO と RADIO を動かす。
 * 処理は RADIO の割り込みと、それと同じ優先度の SWI0 だけで進め、スレッドからは irq_lock の中で
 * キューへ積んで SWI0 を起こす。システムワークキューが忙しくても無線は遅れない。
 */
#include "m2r_rf.h"

#include <nrf.h>
#include <string.h>
#include <zephyr/drivers/clock_control/nrf_clock_control.h>
#include <zephyr/irq.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/random/random.h>

#include "rf_crypto_port.h"
#include "rf_pair.h"
#include "rf_radio.h"

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

#define REPLY_TIMEOUT_US 700
#define HFXO_LEAD_US 500       /* 送る時刻より先に水晶を起動しておく時間 */
#define HFXO_KEEP_US 5000      /* 次の送信までこれより長ければ水晶を止める */
#define STUCK_US 20000         /* RADIO の割り込みが来ないときに作り直すまでの時間 */

enum { RADIO_IDLE, RADIO_TX, RADIO_RX, RADIO_DONE };
enum { HF_OFF, HF_STARTING, HF_ON };

static struct rf_ptx ptx;
static uint8_t tx_buf[RF_FRAME_MAX + 1] __aligned(4), rx_buf[RF_FRAME_MAX + 1] __aligned(4);
static volatile uint8_t radio_state;
static volatile bool got_reply;
/* Count only exchanges after link establishment, not discovery or pairing. */
static uint32_t exchanges, no_reply, connections;

void m2r_rf_quality(uint32_t *sent, uint32_t *missed, uint32_t *reconnects) {
    unsigned int key = irq_lock();
    *sent = exchanges;
    *missed = no_reply;
    *reconnects = connections ? connections - 1 : 0;
    irq_unlock(key);
}
static uint8_t cur_chan, cur_station;
static int64_t busy_since;

static void kick(void) { NVIC_SetPendingIRQ(SWI0_EGU0_IRQn); }

/* ---------- 水晶 ---------- */

static struct onoff_client hf_client;
static uint8_t hf_state;

static void hf_ready(struct onoff_manager *m, struct onoff_client *c, uint32_t state, int res) {
    hf_state = res < 0 ? HF_OFF : HF_ON;
    kick();
}

static void hf_request(void) {
    if (hf_state == HF_OFF) {
        hf_state = HF_STARTING;
        sys_notify_init_callback(&hf_client.notify, hf_ready);
        if (onoff_request(z_nrf_clock_control_get_onoff(CLOCK_CONTROL_NRF_SUBSYS_HF), &hf_client) <
            0) {
            hf_state = HF_OFF;
        }
    }
}

static void hf_release(void) {
    if (hf_state == HF_ON) {
        hf_state = HF_OFF;
        onoff_release(z_nrf_clock_control_get_onoff(CLOCK_CONTROL_NRF_SUBSYS_HF));
    }
}

/* ---------- 実行 ---------- */

static void on_timer(struct k_timer *t) { kick(); }
static K_TIMER_DEFINE(timer, on_timer, NULL);

static void arm(int64_t t, int64_t now) {
    k_timer_start(&timer, K_TICKS(MAX(k_us_to_ticks_ceil64(t - now), 1)), K_NO_WAIT);
}

static void on_radio(void) {
    uint8_t st;

    if (radio_state == RADIO_TX) {
        radio_state = RADIO_RX;
        rf_radio_rx(rx_buf, cur_chan, BIT(cur_station), REPLY_TIMEOUT_US);
    } else if (radio_state == RADIO_RX) {
        got_reply = rf_radio_received(rx_buf, &st);
        radio_state = RADIO_DONE;
        kick();
    }
}

static void engine(const void *arg) {
    int64_t now = rf_now();

    if (radio_state == RADIO_TX || radio_state == RADIO_RX) {
        if (now - busy_since < STUCK_US) {
            return; /* スレッドからの起動。送受信が終われば続きを行う */
        }
        rf_radio_init(on_radio);
        rf_radio_set_net(&ptx.net);
        got_reply = false;
        radio_state = RADIO_DONE;
    }
    if (radio_state == RADIO_DONE) {
        radio_state = RADIO_IDLE;
        if (ptx.up) {
            exchanges++;
            if (!got_reply) no_reply++;
        }
        rf_ptx_result(&ptx, now, got_reply ? rx_buf : NULL);
    }

    int64_t t = rf_ptx_next(&ptx, now);
    if (t == INT64_MAX) {
        hf_release();
        return;
    }
    if (t > now) {
        if (t - now > HFXO_KEEP_US) {
            hf_release();
        }
        if (hf_state != HF_OFF) {
            arm(t, now);
        } else if (t - now > HFXO_LEAD_US) {
            arm(t - HFXO_LEAD_US, now);
        } else {
            hf_request(); /* 起動したら、また呼ばれる */
        }
        return;
    }
    if (hf_state != HF_ON) {
        hf_request();
        if (hf_state == HF_OFF) {
            arm(now + 1000, now);
        }
        return;
    }
    if (rf_ptx_build(&ptx, now, tx_buf) == 0) {
        arm(MAX(rf_ptx_next(&ptx, now), now + 100), now);
        return;
    }
    cur_chan = ptx.chan;
    cur_station = rf_ptx_station(&ptx);
    busy_since = now;
    radio_state = RADIO_TX;
    rf_radio_tx(tx_buf, cur_chan, cur_station);
    arm(now + STUCK_US, now);
}

/* ---------- 上位への通知 ---------- */

K_MSGQ_DEFINE(events, sizeof(struct m2r_rf_event), 24, 8);
static atomic_t overflow;

static void deliver(struct k_work *work) {
    struct m2r_rf_event ev;

    while (k_msgq_get(&events, &ev, K_NO_WAIT) == 0) {
        m2r_rf_on_event(&ev);
    }
    if (atomic_clear(&overflow)) {
        m2r_rf_on_overflow();
    }
}
static K_WORK_DEFINE(deliver_work, deliver);

static void post(const struct m2r_rf_event *ev) {
    if (k_msgq_put(&events, ev, K_NO_WAIT)) {
        atomic_set(&overflow, 1);
    }
    k_work_submit(&deliver_work);
}

static uint8_t latest_keys[RF_REC_MAX];
static bool latest_left;
static struct rf_host latest_host;

static void on_link(void *ctx, bool up) {
    if (up) connections++;
    if (!up) {
        latest_left = false;
        memset(latest_keys, 0, sizeof(latest_keys));
    }
    post(&(struct m2r_rf_event){.type = M2R_RF_EV_LINK, .on = up});
}
static void on_usb(void *ctx, bool ready) {
    post(&(struct m2r_rf_event){.type = M2R_RF_EV_USB, .on = ready});
}
static void on_record(void *ctx, const struct rf_rec *r) {
    if (r->type == RF_REC_OTA) {
        m2r_rf_ota_receive(r); /* 打鍵などの通知と、同じキューを使わない */
        return;
    }
    struct m2r_rf_event ev = {.type = M2R_RF_EV_RECORD, .rec = *r};
    ev.rec.t = rf_now();
    if (r->type == RF_REC_KEYS) {
        memcpy(latest_keys, r->data, r->len);
    } else if (r->type == RF_REC_LEFT_LINK) {
        latest_left = r->data[0];
        if (!latest_left) {
            memset(latest_keys, 0, sizeof(latest_keys));
        }
    } else if (r->type == RF_REC_HOST && r->len == sizeof(latest_host)) {
        memcpy(&latest_host, r->data, sizeof(latest_host));
    }
    post(&ev);
}

#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
#define PAIR_DURATION_US 20000000 /* この間は打鍵が届かない */
static bool pair_resume;
static bool pair_wanted; /* 鍵の計算中に別のドングルへ移ったら、始めない */

static void pair_ready(const uint8_t *pub) {
    uint8_t key[RF_KEY_LEN];

    m2r_rf_current_key(key);
    unsigned int lock = irq_lock();
    if (pair_wanted) {
        pair_wanted = false;
        rf_ptx_pair(&ptx, key, pub, rf_now(), PAIR_DURATION_US, pair_resume);
        rf_radio_set_net(&ptx.net);
    }
    irq_unlock(lock);
    kick();
}
static void pair_kek(const uint8_t *kek) {
    unsigned int lock = irq_lock();
    rf_ptx_pair_kek(&ptx, kek);
    irq_unlock(lock);
    kick();
}
static void on_pair_peer(void *ctx, const uint8_t *pub) { rf_pair_peer(pub, false, pair_kek); }
static void on_pair_done(void *ctx) { post(&(struct m2r_rf_event){.type = M2R_RF_EV_PAIRED}); }

void m2r_rf_link_latest(uint8_t *keys, size_t len, bool *left, bool *usb) {
    unsigned int lock = irq_lock();
    memcpy(keys, latest_keys, len);
    *left = latest_left;
    *usb = ptx.usb;
    irq_unlock(lock);
}

struct rf_host m2r_rf_link_host(void) {
    unsigned int lock = irq_lock();
    struct rf_host h = latest_host;
    irq_unlock(lock);
    return h;
}

void m2r_rf_link_pair(bool resume) {
    pair_resume = resume;
    pair_wanted = true;
    rf_pair_begin(pair_ready);
}
void m2r_rf_link_pair_cancel(void) { pair_wanted = false; }
#endif

static const struct rf_ptx_cb callbacks = {
    .link = on_link,
    .record = on_record,
    .usb = on_usb,
#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
    .pair_peer = on_pair_peer,
    .pair_done = on_pair_done,
#endif
};

void m2r_rf_link_init(uint8_t station) {
    uint32_t seed = sys_rand32_get();

    rf_crypto_port_init();
    rf_ptx_init(&ptx, station, &callbacks, NULL, seed);
    ptx.chan = seed % RF_CHANNELS;
    rf_radio_init(on_radio);
    IRQ_CONNECT(SWI0_EGU0_IRQn, 0, engine, NULL, 0);
    irq_enable(SWI0_EGU0_IRQn);
}

void m2r_rf_link_start(void) {
    if (ptx.state != RF_PTX_OFF) {
        return;
    }
    uint8_t key[RF_KEY_LEN];

    m2r_rf_current_key(key);
    unsigned int lock = irq_lock();
    rf_ptx_start(&ptx, key, rf_now());
    rf_radio_set_net(&ptx.net);
    irq_unlock(lock);
    kick();
}

/* 送受信の途中でもよい。前のドングルからの返信は、鍵が違うので捨てられる */
void m2r_rf_link_switch(void) {
    uint8_t key[RF_KEY_LEN];

    m2r_rf_current_key(key);
    unsigned int lock = irq_lock();
#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
    pair_wanted = false;
#endif
    if (ptx.state != RF_PTX_OFF) { /* 停止中なら、次の start が新しい鍵を使う */
        rf_ptx_switch(&ptx, key, rf_now());
        rf_radio_set_net(&ptx.net);
    }
    irq_unlock(lock);
    kick();
}

void m2r_rf_link_stop(void) {
    rf_ptx_stop(&ptx);
    kick();
    for (int i = 0; i < 20 && radio_state != RADIO_IDLE; i++) {
        k_sleep(K_MSEC(1));
    }
}

bool m2r_rf_link_up(void) { return ptx.up; }
bool m2r_rf_link_idle(void) { return !ptx.up || ptx.arq.q.count == 0; }
bool m2r_rf_link_acked(void) { return rf_ptx_acked(&ptx); }
bool m2r_rf_link_peer(void) { return ptx.up && ptx.peer; }

void m2r_rf_link_push(uint8_t type, const void *data, uint8_t len) {
    unsigned int lock = irq_lock();
    rf_ptx_push(&ptx, type, data, len, rf_now());
    irq_unlock(lock);
    kick();
}

/* Keep room for input. Only the Console worker waits for ACKs. */
bool m2r_live_push(const void *data, uint8_t len) {
    unsigned int lock = irq_lock();
    bool ready = ptx.up && ptx.arq.q.count < 4;
    if (ready) rf_ptx_push(&ptx, RF_REC_LIVE, data, len, rf_now());
    irq_unlock(lock);
    if (ready) kick();
    return ready;
}

void m2r_rf_link_held(bool held) { ptx.held = held; }

void m2r_rf_link_activity(void) {
    unsigned int lock = irq_lock();
    rf_ptx_activity(&ptx, rf_now());
    irq_unlock(lock);
    kick();
}
