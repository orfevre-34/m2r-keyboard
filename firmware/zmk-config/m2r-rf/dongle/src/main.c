/*
 * M2R の USB ドングル。左右からの無線を受け、右の HID レポートを USB へ出し、左の入力を右へ中継する。
 * 無線の処理は RADIO の割り込みで完結し、USB と設定の保存は main スレッドで行う。
 */
#include <string.h>
#include <zephyr/drivers/clock_control/nrf_clock_control.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/kernel.h>
#include <zephyr/random/random.h>
#include <zephyr/settings/settings.h>
#include <zephyr/storage/flash_map.h>
#include <zephyr/sys/reboot.h>
#include <zephyr/usb/class/usb_hid.h>
#include <zephyr/usb/usb_device.h>

#include "rf_crypto_port.h"
#include "rf_host.h"
#include "rf_pair.h"
#include "rf_prx.h"
#include "rf_radio.h"

/* ---------- HID 記述子 ----------
 * レポート 1〜3 は ZMK の右側(HKRO 6 キー、コンシューマー 6 個、ポインティング)と同じ形にする。
 * レポート 4 は診断用(tools/rf-stats.py が読む。読むたびに遅延の集計をやり直す)、
 * レポート 5 は接続と電池の状態(M2R Console が読む)、レポート 7 は PC の OS の推定の診断用
 * (tools/host-os.py が読む)、レポート 8 は左右のファームウェアの更新(M2R Console が使う)で、
 * どれも feature report。hidapi の Windows 版は最も長いレポートに
 * 合わせたバッファーを求めるので、STATS_LEN より長いレポートは加えない */

enum { ID_KBD = 1, ID_CONSUMER, ID_MOUSE, ID_STATS, ID_STATUS };
#define STATS_LEN 44
#define STATUS_LEN 12
#define ID_LIVE 6
#define ID_HOST 7
#define ID_OTA 8
#include <zephyr/sys/byteorder.h>

static const uint8_t hid_desc[] = {
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, /* キーボード */
    0x85, ID_KBD,                       /* */
    0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, /* 修飾キー 8 ビット */
    0x75, 0x01, 0x95, 0x08, 0x81, 0x02, /* */
    0x75, 0x08, 0x95, 0x01, 0x81, 0x03, /* 予約 */
    0x05, 0x07, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x19, 0x00, 0x29, 0xFF, /* キー 6 個 */
    0x75, 0x08, 0x95, 0x06, 0x81, 0x00, /* */
    0xC0,

    0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, /* コンシューマー */
    0x85, ID_CONSUMER,                  /* */
    0x15, 0x00, 0x26, 0xFF, 0x0F, 0x19, 0x00, 0x2A, 0xFF, 0x0F, /* 0〜0xFFF */
    0x75, 0x10, 0x95, 0x06, 0x81, 0x00, /* */
    0xC0,

    0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, /* マウス */
    0x85, ID_MOUSE,                     /* */
    0x09, 0x01, 0xA1, 0x00,             /* */
    0x05, 0x09, 0x19, 0x01, 0x29, 0x05, 0x15, 0x00, 0x25, 0x01, /* ボタン 5 個 */
    0x75, 0x01, 0x95, 0x05, 0x81, 0x02, /* */
    0x75, 0x03, 0x95, 0x01, 0x81, 0x03, /* */
    0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x16, 0x00, 0x80, 0x26, 0xFF, 0x7F, /* X, Y */
    0x75, 0x10, 0x95, 0x02, 0x81, 0x06, /* */
    0x09, 0x38, 0x95, 0x01, 0x81, 0x06, /* 縦ホイール */
    0x05, 0x0C, 0x0A, 0x38, 0x02, 0x81, 0x06, /* 横スクロール(AC Pan) */
    0xC0, 0xC0,

    0x06, 0x52, 0xFF, 0x09, 0x01, 0xA1, 0x01, /* ベンダー定義(診断) */
    0x85, ID_STATS,                           /* */
    0x09, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, STATS_LEN, 0xB1, 0x02, /* */
    0x85, ID_STATUS, 0x09, 0x03, 0x95, STATUS_LEN, 0xB1, 0x02, /* 状態 */
    0x85, ID_LIVE, 0x09, 0x04, 0x95, STATS_LEN, 0xB1, 0x02,
    0x85, ID_HOST, 0x09, 0x05, 0x95, STATS_LEN, 0xB1, 0x02, /* PC の OS の推定 */
    0x85, ID_OTA, 0x09, 0x06, 0x95, STATS_LEN, 0xB1, 0x02,  /* 左右のファームウェアの更新 */
    0xC0,
};

/* ---------- 統計 ---------- */

struct latency {
    uint16_t n, max; /* max と sum は RF_AGE_UNIT_US 単位 */
    uint32_t sum;
} __packed;

struct stats {
    uint8_t version, chan, flags, left_battery;
    struct latency left;  /* 左の打鍵 → 右が受け取るまで */
    struct latency right; /* 右がレポートを作る → USB へ渡し終えるまで */
    uint32_t n_rx, n_bad, n_retry, n_hop; /* n_hop は損失で移った回数(左右どちらの損失でも) */
    uint16_t turnaround_max; /* 受信の完了から返信の開始まで(us) */
    uint16_t hop_left;       /* n_hop のうち、左の損失で移った回数(下位 16 ビット) */
    uint16_t search;         /* 右からの受信が途絶えて、探すためにチャネルを変えた回数(下位 16 ビット) */
    uint16_t reserved;
} __packed;
BUILD_ASSERT(sizeof(struct stats) == STATS_LEN);

struct host_report {
    uint8_t version, os, configured, count, judged, reserved;
    uint16_t epoch;
    uint16_t len[RF_HOST_LOG];
} __packed;
BUILD_ASSERT(sizeof(struct host_report) == STATS_LEN);

static struct latency lat_left, lat_right;
static uint32_t turn_max;

static void lat_add(struct latency *l, uint32_t age) {
    l->n++;
    l->sum += age;
    l->max = MAX(l->max, MIN(age, UINT16_MAX));
}

/* ---------- 無線 ---------- */

static struct rf_prx prx;
static uint8_t rx_buf[RF_FRAME_MAX + 1] __aligned(4), tx_buf[RF_FRAME_MAX + 1] __aligned(4);
static bool transmitting;
static uint8_t rx_chan;

static void listen(void) {
    uint8_t stations = (prx.have_net ? BIT(RF_LEFT) | BIT(RF_RIGHT) : 0) |
                       (prx.pairing ? BIT(RF_PAIRING) : 0);

    transmitting = false;
    rx_chan = prx.chan;
    rf_radio_rx(rx_buf, rx_chan, stations, 0);
}

static void on_radio(void) {
    uint32_t t0 = k_cycle_get_32();
    uint8_t station;

    if (!transmitting && rf_radio_received(rx_buf, &station)) {
        uint8_t chan = rx_chan;

        if (rf_prx_frame(&prx, rf_now(), station, rx_buf, tx_buf)) {
            transmitting = true;
            rf_radio_tx(tx_buf, chan, station);
            turn_max = MAX(turn_max, k_cycle_get_32() - t0);
            return;
        }
    }
    if (transmitting) {
        /* ACK を送り終えた直後は、受け取った相手がすぐには次を送ってこない(復号と次の暗号化で
         * 200us 以上かかる)。この間に、他のチャネルの雑音を約 60us で測る */
        int c = rf_prx_scan(&prx, rf_now());
        if (c >= 0) {
            int dbm = rf_radio_noise((uint8_t)c);
            if (dbm < 0) {
                rf_prx_noise(&prx, rf_now(), (uint8_t)c, dbm);
            }
        }
    }
    listen();
}

static void on_tick(struct k_timer *t);
static K_TIMER_DEFINE(tick_timer, on_tick, NULL);

static void on_tick(struct k_timer *t) {
    unsigned int lock = irq_lock();
    int64_t now = rf_now();
    int64_t next = rf_prx_tick(&prx, now);

    if (!transmitting && rx_chan != prx.chan) {
        rf_radio_disable(); /* 割り込みで受信し直す。受信を終えたフレームがあれば処理される */
    }
    irq_unlock(lock);
    k_timer_start(t, K_USEC(CLAMP(next - now, 500, 5000)), K_NO_WAIT);
}

/* ---------- USB への出力 ---------- */

static const struct device *hid;
static struct rf_queue out;
static struct rf_rec last_kbd = {.type = RF_REC_KBD, .len = 8};
static struct rf_rec last_consumer = {.type = RF_REC_CONSUMER, .len = 12};
static K_SEM_DEFINE(wake, 0, 1);
static atomic_t in_busy, configured, suspended, resend;
static int64_t writing_since; /* 右の遅延を測る対象の時刻。0 なら測らない */

static bool prx_room(void *ctx) { return out.count + 10 < RF_QUEUE_LEN; }

static void out_push(uint8_t type, const void *data, uint8_t len, uint16_t age) {
    unsigned int lock = irq_lock();
    rf_queue_push(&out, type, data, len, rf_now(), age);
    irq_unlock(lock);
    k_sem_give(&wake);
}

/* Radio ISR appends in order. Only publish complete replies to the host. */
static uint8_t live_status[4];
static struct {
    uint16_t id, size, cursor;
    uint8_t flags, bytes[16384];
} live;

static void prx_record(void *ctx, const struct rf_rec *r) {
    static const uint8_t want[] = {
        [RF_REC_KBD] = 8, [RF_REC_CONSUMER] = 12, [RF_REC_MOUSE] = sizeof(struct rf_mouse)};

    if (r->type == RF_REC_LAYER && r->len == sizeof(live_status)) {
        memcpy(live_status, r->data, sizeof(live_status));
    } else if (r->type == RF_REC_LIVE && r->len >= 5 && live.id && !live.flags &&
               sys_get_le16(r->data) == live.id) {
        if (sys_get_le16(r->data + 2) != live.size || live.size + r->len - 5 > sizeof(live.bytes)) {
            live.flags = 3;
            return;
        }
        memcpy(live.bytes + live.size, r->data + 5, r->len - 5);
        live.size += r->len - 5;
        live.flags = r->data[4];
    } else if (r->type == RF_REC_STAT) {
        struct latency l;

        if (r->len == sizeof(l)) {
            memcpy(&l, r->data, sizeof(l));
            lat_left.n += l.n;
            lat_left.sum += l.sum;
            lat_left.max = MAX(lat_left.max, l.max);
        }
    } else if (r->type < ARRAY_SIZE(want) && r->len == want[r->type]) {
        out_push(r->type, r->data, r->len, r->age);
    }
}

/* 右が消えたら、押したままのキーとボタンをすべて離す */
static void prx_right_down(void *ctx) {
    static const uint8_t zero[12];

    memset(live_status, 0, sizeof(live_status));
    live.id = 0;
    out_push(RF_REC_KBD, zero, 8, 0);
    out_push(RF_REC_CONSUMER, zero, 12, 0);
    out_push(RF_REC_MOUSE, zero, sizeof(struct rf_mouse), 0);
}

/* 左右のファームウェアの更新。内容は解釈せず、Console と左右の間で中継する(core/rf_ota.h) */
static struct {
    uint8_t station; /* 最後に送った相手。この相手からの状態だけを残す */
    uint8_t count;   /* 状態を受け取った回数 */
    uint8_t len, data[RF_REC_MAX];
} ota;

static void prx_ota(void *ctx, uint8_t station, const struct rf_rec *r) {
    if (station == ota.station) {
        ota.count++;
        ota.len = r->len;
        memcpy(ota.data, r->data, r->len);
    }
}

static void on_in_ready(const struct device *dev) {
    if (writing_since) {
        lat_add(&lat_right, (uint32_t)((rf_now() - writing_since) / RF_AGE_UNIT_US));
        writing_since = 0;
    }
    atomic_clear(&in_busy);
    k_sem_give(&wake);
}

/* ---------- PC の OS の推定 ---------- */

static struct rf_host_probe probe;

static void host_changed(void) { rf_prx_host(&prx, rf_now(), probe.epoch, probe.os); }

/* 標準要求のたびに、Zephyr の usb_device.c が最初に呼ぶ。記録だけして、処理は元の関数に任せる */
int __real_usb_handle_os_desc(struct usb_setup_packet *setup, int32_t *len, uint8_t **data);
int __wrap_usb_handle_os_desc(struct usb_setup_packet *setup, int32_t *len, uint8_t **data) {
    if (setup->bmRequestType == 0x80 && setup->bRequest == USB_SREQ_GET_DESCRIPTOR &&
        USB_GET_DESCRIPTOR_TYPE(setup->wValue) == USB_DESC_STRING) {
        unsigned int lock = irq_lock();
        rf_host_request(&probe, setup->wLength, rf_now());
        irq_unlock(lock);
    }
    return __real_usb_handle_os_desc(setup, len, data);
}

static void poll_host(void) {
    unsigned int lock = irq_lock();
    if (rf_host_poll(&probe, atomic_get(&configured), rf_now())) {
        host_changed();
    }
    irq_unlock(lock);
}

/* [版数 = 1, フラグ, 左の残量, 右の残量, 右の状態 4, Console の命令に対応 = 1, 鍵の識別子 2, 予約]
 * フラグ: 0 左と接続、1 右と接続、2 鍵あり、3 ペアリング受付中、4 左の残量が有効、5 右の残量が有効 */
static void fill_status(uint8_t *b) {
    bool left = prx.st[RF_LEFT].up, right = prx.st[RF_RIGHT].up;

    memset(b, 0, STATUS_LEN);
    b[0] = 1;
    b[1] = left | right << 1 | prx.have_net << 2 | prx.pairing << 3 |
           (left && prx.left_battery) << 4 | (right && prx.right_battery_ok) << 5;
    b[2] = prx.left_battery;
    b[3] = prx.right_battery;
    memcpy(b + 4, live_status, sizeof(live_status));
    b[8] = 1;
    sys_put_le16(prx.have_net ? prx.net.id : 0, b + 9);
}

/* Console からの命令 [ID_STATUS][命令]。USB の処理中なので、main スレッドで実行する */
enum { CMD_PAIR = 1, CMD_FORGET };
static atomic_t command;

static int on_get_report(const struct device *dev, struct usb_setup_packet *setup, int32_t *len,
                         uint8_t **data) {
    static uint8_t buf[1 + STATS_LEN];

    if (setup->wValue == ((3 << 8) | ID_LIVE)) {
        unsigned int key = irq_lock();
        memset(buf, 0, sizeof(buf));
        buf[0] = ID_LIVE;
        sys_put_le16(live.id, buf + 1);
        if (live.flags) {
            uint8_t n = MIN(live.size - live.cursor, STATS_LEN - 4);
            memcpy(buf + 5, live.bytes + live.cursor, n);
            live.cursor += n;
            buf[3] = live.cursor == live.size ? live.flags : 0;
            buf[4] = n;
        }
        irq_unlock(key);
        *data = buf;
        *len = sizeof(buf);
        return 0;
    }
    if (setup->wValue == ((3 << 8) | ID_STATUS)) {
        unsigned int key = irq_lock();

        buf[0] = ID_STATUS;
        fill_status(&buf[1]);
        irq_unlock(key);
        *data = buf;
        *len = 1 + STATUS_LEN;
        return 0;
    }
    if (setup->wValue == ((3 << 8) | ID_HOST)) {
        unsigned int key = irq_lock();
        struct host_report h = {
            .version = 1,
            .os = probe.os,
            .configured = atomic_get(&configured) != 0,
            .count = probe.count,
            .judged = probe.judged,
            .epoch = probe.epoch,
        };
        memcpy(h.len, probe.len, sizeof(h.len));
        irq_unlock(key);
        buf[0] = ID_HOST;
        memcpy(&buf[1], &h, sizeof(h));
        *data = buf;
        *len = sizeof(buf);
        return 0;
    }
    if (setup->wValue == ((3 << 8) | ID_OTA)) {
        /* [版数 = 1][bit0 左と接続、bit1 右と接続][相手][受け取った回数][長さ][最後の状態] */
        unsigned int key = irq_lock();
        memset(buf, 0, sizeof(buf));
        buf[0] = ID_OTA;
        buf[1] = 1;
        buf[2] = prx.st[RF_LEFT].up | prx.st[RF_RIGHT].up << 1;
        buf[3] = ota.station;
        buf[4] = ota.count;
        buf[5] = ota.len;
        memcpy(buf + 6, ota.data, ota.len);
        irq_unlock(key);
        *data = buf;
        *len = sizeof(buf);
        return 0;
    }
    if (setup->wValue != ((3 << 8) | ID_STATS)) { /* feature report だけ */
        return -ENOTSUP;
    }
    unsigned int lock = irq_lock();
    struct stats s = {
        .version = 1,
        .chan = rf_channels[prx.chan],
        .flags = prx.st[RF_LEFT].up | prx.st[RF_RIGHT].up << 1 | prx.have_net << 2 |
                 prx.pairing << 3,
        .left_battery = prx.left_battery,
        .left = lat_left,
        .right = lat_right,
        .n_rx = prx.n_rx,
        .n_bad = prx.n_bad,
        .n_retry = prx.n_retry,
        .n_hop = prx.n_hop,
        .turnaround_max = MIN(k_cyc_to_us_ceil32(turn_max), UINT16_MAX),
        .hop_left = (uint16_t)prx.n_hop_left,
        .search = (uint16_t)prx.n_search,
    };
    /* 遅延は、読むたびに集計し直す */
    memset(&lat_left, 0, sizeof(lat_left));
    memset(&lat_right, 0, sizeof(lat_right));
    turn_max = 0;
    irq_unlock(lock);
    buf[0] = ID_STATS;
    memcpy(&buf[1], &s, sizeof(s));
    *data = buf;
    *len = sizeof(buf);
    return 0;
}

/* [ID][相手][長さ][レコード]。送信待ちが多ければ -EBUSY(Console が送り直す) */
static int send_ota(const uint8_t *d, int32_t len) {
    if (len < 5 || d[1] < RF_LEFT || d[1] > RF_RIGHT || d[2] < 2 || d[2] > RF_REC_MAX ||
        d[2] + 3 > len) {
        return -EINVAL;
    }
    unsigned int key = irq_lock();
    if (ota.station != d[1]) {
        ota.station = d[1];
        ota.len = 0;
    }
    bool ok = rf_prx_ota(&prx, rf_now(), d[1], d + 3, d[2]);
    irq_unlock(key);
    return ok ? 0 : -EBUSY;
}

static int on_set_report(const struct device *dev, struct usb_setup_packet *setup, int32_t *len,
                         uint8_t **data) {
    if (setup->wValue == ((3 << 8) | ID_OTA) && *len > 0 && (*data)[0] == ID_OTA) {
        return send_ota(*data, *len);
    }
    if (setup->wValue == ((3 << 8) | ID_STATUS) && *len >= 2 && (*data)[0] == ID_STATUS) {
        if ((*data)[1] < CMD_PAIR || (*data)[1] > CMD_FORGET) {
            return -EINVAL;
        }
        atomic_set(&command, (*data)[1]);
        k_sem_give(&wake);
        return 0;
    }
    if (setup->wValue != ((3 << 8) | ID_LIVE) || *len < 7 || (*data)[0] != ID_LIVE)
        return -ENOTSUP;
    uint8_t n = (*data)[1];
    uint8_t *packet = *data + 2;
    if (n < 5 || n > RF_REC_MAX || n + 2 > *len) return -EINVAL;
    unsigned int key = irq_lock();
    struct rf_queue *q = &prx.st[RF_RIGHT].arq.q;
    if (!live_status[0] || !prx.st[RF_RIGHT].up || q->count >= RF_QUEUE_LEN - 4) {
        irq_unlock(key);
        return -EBUSY;
    }
    if (!sys_get_le16(packet + 2)) {
        live.id = sys_get_le16(packet);
        live.size = live.cursor = live.flags = 0;
    }
    rf_queue_push(q, RF_REC_LIVE, packet, n, rf_now(), 0);
    irq_unlock(key);
    return 0;
}

static const struct hid_ops ops = {.int_in_ready = on_in_ready, .get_report = on_get_report,
                                   .set_report = on_set_report};

static void on_usb(enum usb_dc_status_code status, const uint8_t *param) {
    switch (status) {
    case USB_DC_CONFIGURED:
        atomic_clear(&suspended);
        atomic_clear(&in_busy);
        atomic_set(&configured, 1);
        atomic_set(&resend, 1); /* 挿し直しや PC の再起動のあと、いま押しているキーを送る */
        break;
    case USB_DC_SUSPEND:
        atomic_set(&suspended, 1);
        break;
    case USB_DC_RESUME:
        atomic_clear(&suspended);
        atomic_set(&resend, 1);
        break;
    case USB_DC_RESET: { /* 列挙のやり直し。別の PC かもしれないので、右の Console の通知も無効にする */
        unsigned int lock = irq_lock();
        rf_host_reset(&probe);
        host_changed();
        irq_unlock(lock);
    }
        __fallthrough;
    case USB_DC_DISCONNECTED:
    case USB_DC_ERROR:
        atomic_clear(&configured);
        atomic_clear(&in_busy);
        break;
    default:
        return;
    }
    prx.usb_ready = atomic_get(&configured);
    k_sem_give(&wake);
}

static bool write_report(const struct rf_rec *r) {
    uint8_t buf[1 + 12];
    static const uint8_t ids[] = {
        [RF_REC_KBD] = ID_KBD, [RF_REC_CONSUMER] = ID_CONSUMER, [RF_REC_MOUSE] = ID_MOUSE};

    buf[0] = ids[r->type];
    memcpy(&buf[1], r->data, r->len);
    writing_since = r->t ? r->t - (int64_t)r->age * RF_AGE_UNIT_US : 0;
    atomic_set(&in_busy, 1);
    if (hid_int_ep_write(hid, buf, 1 + r->len, NULL)) {
        writing_since = 0;
        atomic_clear(&in_busy);
        return false;
    }
    return true;
}

/* 1 件ずつ送る。送れなければ false(少し待って呼び直す) */
static bool pump(void) {
    while (!atomic_get(&in_busy)) {
        struct rf_rec r;

        if (atomic_get(&configured) && !atomic_get(&suspended) && atomic_get(&resend)) {
            r = atomic_get(&resend) == 1 ? last_kbd : last_consumer;
            r.t = 0;
            if (!write_report(&r)) {
                return false;
            }
            atomic_set(&resend, atomic_get(&resend) == 1 ? 2 : 0);
            continue;
        }

        unsigned int lock = irq_lock();
        bool any = out.count > 0;
        if (any) {
            r = *rf_queue_at(&out, 0);
            out.inflight = 1; /* 送っている間は、後から来た移動量を合算させない */
        }
        irq_unlock(lock);
        if (!any) {
            return true;
        }
        /* USB がつながっていない間と PC のスリープ中は、キーの最後の状態だけを覚える。溜めると
         * 右が送り直しを続けて電池を使う */
        if (atomic_get(&configured)) {
            static const uint8_t none[12];

            if (!atomic_get(&suspended)) {
                if (!write_report(&r)) {
                    return false;
                }
            } else if (r.type != RF_REC_MOUSE && memcmp(r.data, none, r.len)) {
                usb_wakeup_request();
            }
        }
        if (r.type == RF_REC_KBD) {
            last_kbd = r;
        } else if (r.type == RF_REC_CONSUMER) {
            last_consumer = r;
        }
        lock = irq_lock();
        rf_queue_pop(&out, 1);
        irq_unlock(lock);
    }
    return true;
}

/* ---------- ペアリング ---------- */

static const struct gpio_dt_spec button = GPIO_DT_SPEC_GET(DT_ALIAS(m2r_button), gpios);
static const struct gpio_dt_spec led_link = GPIO_DT_SPEC_GET(DT_ALIAS(m2r_led_link), gpios);
static const struct gpio_dt_spec led_pair = GPIO_DT_SPEC_GET(DT_ALIAS(m2r_led_pair), gpios);

#define KEY_NAME "m2r_rf/net"
static uint8_t new_key[RF_KEY_LEN];
static atomic_t save_key;

static void relisten(void) {
    if (!transmitting) {
        rf_radio_disable(); /* 受け付ける局の集合を反映する */
    }
}

static void pair_ready(const uint8_t *pub) {
    unsigned int lock = irq_lock();
    /* 鍵がなければ待ち続ける。あれば 60 秒で閉じる */
    rf_prx_pair_open(&prx, pub, prx.have_net ? rf_now() + 60000000 : INT64_MAX);
    relisten();
    irq_unlock(lock);
}
static void pair_kek(const uint8_t *kek) {
    unsigned int lock = irq_lock();
    rf_prx_pair_kek(&prx, kek);
    irq_unlock(lock);
}
static void prx_pair_peer(void *ctx, const uint8_t *pub) { rf_pair_peer(pub, true, pair_kek); }
static void prx_pair_done(void *ctx, const uint8_t *key) {
    memcpy(new_key, key, sizeof(new_key));
    rf_radio_set_net(&prx.net);
    atomic_set(&save_key, 1);
    k_sem_give(&wake);
}

static int load_key(const char *name, size_t len, settings_read_cb read, void *arg, void *param) {
    if (name && !strcmp(name, "net") && len == RF_KEY_LEN &&
        read(arg, new_key, RF_KEY_LEN) == RF_KEY_LEN) {
        *(bool *)param = true;
    }
    return 0;
}

static const struct rf_prx_cb callbacks = {
    .room = prx_room,
    .record = prx_record,
    .right_down = prx_right_down,
    .pair_peer = prx_pair_peer,
    .pair_done = prx_pair_done,
    .ota = prx_ota,
};

/* 50ms ごと: ボタンの 3 秒長押しでペアリングを受け付ける。LED は緑 = 右と接続、青の点滅 = 受付中 */
static void poll_ui(void) {
    static uint8_t held, blink;

    held = gpio_pin_get_dt(&button) > 0 ? MIN(held + 1, 61) : 0;
    if (held == 60) {
        rf_pair_begin(pair_ready);
    }
    blink++;
    gpio_pin_set_dt(&led_link, prx.st[RF_RIGHT].up);
    gpio_pin_set_dt(&led_pair, prx.pairing && (blink & 4));
}

static void run_command(void) {
    switch (atomic_clear(&command)) {
    case CMD_PAIR:
        if (!prx.pairing) {
            rf_pair_begin(pair_ready);
        }
        break;
    case CMD_FORGET: /* 鍵がなければ、起動した時点から受け付ける */
        if (settings_delete(KEY_NAME) == 0) {
            k_sleep(K_MSEC(100)); /* 命令への応答が PC に届くまで */
            sys_reboot(SYS_REBOOT_COLD);
        }
        break;
    }
}

int main(void) {
    struct onoff_client hf;
    bool have_key = false;

    gpio_pin_configure_dt(&button, GPIO_INPUT);
    gpio_pin_configure_dt(&led_link, GPIO_OUTPUT_INACTIVE);
    gpio_pin_configure_dt(&led_pair, GPIO_OUTPUT_INACTIVE);

    hid = device_get_binding("HID_0");
    usb_hid_register_device(hid, hid_desc, sizeof(hid_desc), &ops);
    usb_hid_init(hid);

    rf_crypto_port_init();
    rf_prx_init(&prx, &callbacks, NULL);
    /* 起動のたびに違う番号から始める。別の PC に挿し替えたことを右が見分けるため */
    /* rf_random は、この時点ではまだ乱数の用意ができていない */
    while (sys_csrand_get(&probe.epoch, sizeof(probe.epoch))) {
        k_sleep(K_MSEC(1));
    }
    rf_host_reset(&probe);
    host_changed();
    if (settings_subsys_init()) { /* 前に入っていたソフトの内容が残っている */
        const struct flash_area *fa;

        if (flash_area_open(FIXED_PARTITION_ID(storage_partition), &fa) == 0) {
            flash_area_erase(fa, 0, fa->fa_size);
            flash_area_close(fa);
        }
        settings_subsys_init();
    }
    settings_load_subtree_direct("m2r_rf", load_key, &have_key);

    /* 常に受信するので、水晶は止めない */
    sys_notify_init_spinwait(&hf.notify);
    onoff_request(z_nrf_clock_control_get_onoff(CLOCK_CONTROL_NRF_SUBSYS_HF), &hf);
    int res;
    while (sys_notify_fetch_result(&hf.notify, &res) == -EAGAIN) {
        k_sleep(K_MSEC(1));
    }

    rf_radio_init(on_radio);
    if (have_key) {
        rf_prx_set_net(&prx, new_key);
        rf_radio_set_net(&prx.net);
    } else {
        rf_pair_begin(pair_ready);
    }
    unsigned int lock = irq_lock();
    listen();
    irq_unlock(lock);
    k_timer_start(&tick_timer, K_MSEC(1), K_NO_WAIT);
    usb_enable(on_usb);

    int64_t next_ui = k_uptime_get();
    bool retry = false;
    for (;;) {
        k_sem_take(&wake, retry ? K_MSEC(2) : K_MSEC(50));
        retry = !pump();
        if (atomic_clear(&save_key)) {
            settings_save_one(KEY_NAME, new_key, sizeof(new_key));
        }
        run_command();
        if (k_uptime_get() >= next_ui) {
            next_ui = k_uptime_get() + 50;
            poll_ui();
            poll_host();
        }
    }
    return 0;
}
