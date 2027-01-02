#include "rf_ptx.h"

#include <string.h>

#define SWEEP (RF_CHANNELS * 2)
#define LINKED_TRIES 27 /* 元のチャネルを挟みながら全チャネルを 1 周半 */
#define BURST_PAUSE_US 60000

static uint32_t prng(struct rf_ptx *p) {
    p->prng ^= p->prng << 13;
    p->prng ^= p->prng >> 17;
    p->prng ^= p->prng << 5;
    return p->prng;
}

/* 左右が同時に送って衝突したとき、同じ間隔で再送し続けないようにずらす。
 * 初回は左の送信と応答に必要な約 0.7ms を確保し、右が次の送信で左の入力を受け取れるようにします。 */
static int64_t backoff(struct rf_ptx *p) {
    if (p->state == RF_PTX_LINKED && p->fails == 1) {
        return (p->station == RF_LEFT ? 0 : 1200) + (int64_t)(prng(p) % 4) * 100;
    }
    uint32_t steps = p->station == RF_LEFT ? 12 : 8;
    return (p->station == RF_LEFT ? 100 : 0) + (int64_t)(prng(p) % steps) * 100;
}

static void next_chan(struct rf_ptx *p) { p->chan = (uint8_t)((p->chan + 1) % RF_CHANNELS); }

static void start_hello(struct rf_ptx *p, int64_t now) {
    p->state = RF_PTX_HELLO;
    p->have_r = false;
    p->burst_left = SWEEP;
    p->burst_at = now;
    p->stage_start = now;
    p->fails = 0;
}

static void link_down(struct rf_ptx *p) {
    if (p->up) {
        p->up = false;
        p->usb = p->peer = false;
        rf_arq_reset(&p->arq, false);
        p->cb->link(p->ctx, false);
    }
}

void rf_ptx_init(struct rf_ptx *p, uint8_t station, const struct rf_ptx_cb *cb, void *ctx,
                 uint32_t seed) {
    memset(p, 0, sizeof(*p));
    p->station = station;
    p->cb = cb;
    p->ctx = ctx;
    p->prng = seed ? seed : 1;
    p->state = RF_PTX_OFF;
    p->alt = UINT8_MAX;
}

void rf_ptx_start(struct rf_ptx *p, const uint8_t net_key[RF_KEY_LEN], int64_t now) {
    rf_net_init(&p->net, net_key);
    p->last_activity = now;
    p->not_before = now;
    start_hello(p, now);
}

void rf_ptx_stop(struct rf_ptx *p) { p->state = RF_PTX_OFF; }

void rf_ptx_switch(struct rf_ptx *p, const uint8_t net_key[RF_KEY_LEN], int64_t now) {
    link_down(p);
    p->alt = UINT8_MAX;
    p->fail_since = 0;
    rf_ptx_start(p, net_key, now);
}

void rf_ptx_pair(struct rf_ptx *p, const uint8_t net_key[RF_KEY_LEN], const uint8_t pub[RF_PUB_LEN],
                 int64_t now, int64_t duration, bool resume) {
    link_down(p);
    rf_net_init(&p->net, net_key);
    memcpy(p->net_key, net_key, RF_KEY_LEN);
    memcpy(p->pub, pub, RF_PUB_LEN);
    p->have_kek = false;
    p->pair_peer_ok = false;
    p->state = RF_PTX_PAIR;
    p->pair_until = now + duration;
    p->resume_after_pair = resume;
    p->burst_left = SWEEP;
    p->burst_at = p->stage_start = p->not_before = now;
}

void rf_ptx_pair_kek(struct rf_ptx *p, const uint8_t kek[RF_KEY_LEN]) {
    memcpy(p->kek.key, kek, RF_KEY_LEN);
    p->kek.tx = p->kek.rx = 0;
    p->have_kek = true;
}

void rf_ptx_activity(struct rf_ptx *p, int64_t now) {
    p->last_activity = now;
    if (p->state == RF_PTX_HELLO) {
        /* 操作があれば探索の間隔を最短へ戻す。操作が続いても連続送信にはしない */
        p->stage_start = now;
        if (p->burst_left == 0 && p->burst_at > p->burst_end + BURST_PAUSE_US) {
            p->burst_at = p->burst_end + BURST_PAUSE_US;
        }
    }
}

void rf_ptx_push(struct rf_ptx *p, uint8_t type, const void *data, uint8_t len, int64_t now) {
    rf_ptx_activity(p, now);
    if (p->up) { /* 切断中の分は積まない。再接続時に現在の状態を送る */
        rf_queue_push(&p->arq.q, type, data, len, now, 0);
    }
}

static int64_t interval(const struct rf_ptx *p, int64_t now) {
    if (p->station == RF_LEFT) {
        if (now < p->fast_until) {
            return RF_POLL_ACTIVE_US;
        }
        if (p->held && now < p->recovery_until) {
            return RF_RECOVERY_HELD_US;
        }
        return p->held ? RF_KEEPALIVE_HELD_US : RF_KEEPALIVE_US;
    }
    int64_t idle = now - p->last_activity;
    return idle < RF_ACTIVE_US  ? RF_POLL_ACTIVE_US
           : idle < RF_RELAX_US ? RF_POLL_RELAX_US
                                : RF_POLL_IDLE_US;
}

int64_t rf_ptx_next(struct rf_ptx *p, int64_t now) {
    if (p->state == RF_PTX_PAIR && now >= p->pair_until) {
        if (!p->resume_after_pair) {
            p->pair_until = INT64_MAX; /* 相手がいないので、間隔を空けて待ち続ける */
        } else {
            start_hello(p, now);
        }
    }
    /* 左は無操作時に 1 秒黙るのが正常なので、返信が途絶えてからの時間で切断とみなす */
    if (p->up && p->fail_since && now - p->fail_since > RF_LINK_TIMEOUT_US) {
        if (p->state == RF_PTX_LINKED) {
            start_hello(p, now);
        }
        link_down(p);
    }

    int64_t t = now;
    switch (p->state) {
    case RF_PTX_OFF:
        return INT64_MAX;
    case RF_PTX_LINKED:
        if (p->fails == 0 && p->arq.q.count == 0) {
            /* ドングルは、知らされた時間を基に切断を判断する。間隔を延ばすときも、次の 1 回は守る */
            int64_t gap = interval(p, now);
            t = p->last_ok + (p->promised && p->promised < gap ? p->promised : gap);
            if (p->ack_at && p->ack_at < t) {
                t = p->ack_at;
            }
        }
        break;
    default:
        if (p->burst_left == 0) {
            t = p->burst_at;
        }
        break;
    }
    return t > p->not_before ? t : p->not_before;
}

size_t rf_ptx_build(struct rf_ptx *p, int64_t now, uint8_t *f) {
    p->n_tx++;
    if (p->state == RF_PTX_LINKED) {
        uint8_t body[RF_BODY_MAX];
        int64_t hint;

        p->promised = interval(p, now);
        hint = p->promised / RF_HINT_UNIT_US + 1;

        body[0] = (p->fails > RF_DATA_RETRIES ? RF_DATA_RETRIES : p->fails) |
                  (p->held ? RF_DATA_HELD : 0) | (p->resume ? RF_DATA_RESUME : 0);
        size_t n = rf_arq_fill(&p->arq, &body[1], &body[RF_BODY_HDR], now);
        body[2] = p->arq.rx_seq;
        body[3] = (uint8_t)(hint > 255 ? 255 : hint);
        n = rf_seal(&p->s, RF_F_DATA, p->station, body, RF_BODY_HDR + n, f);
        if (n) {
            return n;
        }
        start_hello(p, now); /* カウンターを使い切った */
    }

    if (p->burst_left == 0) {
        p->burst_left = SWEEP;
    }
    if (p->state == RF_PTX_PAIR) {
        if (p->have_kek) {
            p->kek.tx = 0; /* 再送も同じ平文・同じノンスなので、同一のフレームになる */
            return rf_seal(&p->kek, RF_F_PAIR_KEY, RF_PAIRING, p->net_key, RF_KEY_LEN, f);
        }
        f[0] = RF_F_PAIR_REQ;
        f[1] = RF_PUB_LEN;
        memcpy(&f[2], p->pub, RF_PUB_LEN);
        return RF_HDR_LEN + RF_PUB_LEN;
    }
    if (!p->have_r) {
        if (!rf_random(p->r, sizeof(p->r))) {
            p->not_before = now + 2000;
            return 0;
        }
        p->have_r = true;
    }
    return rf_make_hello(&p->net, p->station, p->r, f);
}

static void accept_ack(struct rf_ptx *p, int64_t now, const uint8_t *body, int len) {
    struct rf_rec rec;

    p->last_ok = now;
    p->fail_since = 0;
    p->fails = 0;
    p->ack_at = 0;
    p->resume = false;
    if (body[0] & RF_ACK_RESTART) {
        rf_arq_reset(&p->arq, true);
    }
    rf_arq_acked(&p->arq, body[2]);
    if (body[3] < RF_CHANNELS) {
        p->chan = body[3];
    }
    p->alt = body[0] & RF_ACK_NEXT ? (body[0] >> RF_ACK_NEXT_SHIFT) & (RF_CHANNELS - 1) : UINT8_MAX;
    if (body[0] & RF_ACK_BUSY) {
        /* PC が受け取らない状態が続いても、無操作なら間隔を空ける */
        p->not_before = now + (now - p->last_activity > RF_ACTIVE_US ? RF_POLL_IDLE_US : 2000);
    }
    p->peer = body[0] & RF_ACK_PEER;
    bool usb = body[0] & RF_ACK_USB;
    if (usb != p->usb) {
        p->usb = usb;
        p->cb->usb(p->ctx, usb);
    }
    if (rf_arq_accept(&p->arq, body[1])) {
        const uint8_t *b = &body[RF_BODY_HDR];
        int left = len - RF_BODY_HDR, n;
        /* 受領を早めに返し、続きがあれば受け取る。直後に出る HID レポートと 1 回にまとめる */
        p->ack_at = now + 1000;
        while ((n = rf_rec_decode(b, (size_t)left, &rec)) > 0) {
            rec.age += RF_HOP_US / RF_AGE_UNIT_US;
            rf_ptx_activity(p, now); /* 左の打鍵中は右の間隔も短く保つ */
            if (rec.type == RF_REC_OTA) {
                p->fast_until = now + RF_OTA_FAST_US;
            }
            p->cb->record(p->ctx, &rec);
            b += n;
            left -= n;
        }
    }
}

static bool on_reply(struct rf_ptx *p, int64_t now, const uint8_t *f) {
    uint8_t body[RF_BODY_MAX], d[8];
    int n;

    switch (p->state) {
    case RF_PTX_LINKED:
        n = rf_open(&p->s, RF_F_ACK, p->station, f, body, sizeof(body));
        if (n < RF_BODY_HDR) {
            return false;
        }
        accept_ack(p, now, body, n);
        return true;

    case RF_PTX_HELLO:
        if (!p->have_r || !rf_check_welcome(&p->net, p->station, f, p->r, d)) {
            return false;
        }
        rf_session_init(&p->s, &p->net, p->station, p->r, d);
        p->have_r = false;
        /* 切断と判断していなければ、番号を引き継いで二重の受領と欠落を防ぐ */
        p->resume = p->up;
        if (!p->up) {
            rf_arq_reset(&p->arq, false);
        }
        p->state = RF_PTX_LINKED;
        p->up = true;
        p->fails = 0;
        p->fail_since = 0;
        p->ack_at = 0;
        p->last_ok = now;
        p->n_session++;
        p->cb->link(p->ctx, true);
        return true;

    case RF_PTX_PAIR:
        if (f[0] == RF_F_PAIR_RSP && f[1] == RF_PUB_LEN && !p->have_kek) {
            if (!p->pair_peer_ok) {
                p->pair_peer_ok = true;
                p->cb->pair_peer(p->ctx, &f[2]);
            }
            p->not_before = now + 20000; /* 鍵の計算を待つ間は送る間隔を空ける */
            return true;
        }
        if (p->have_kek) {
            p->kek.rx = 0;
            if (rf_open(&p->kek, RF_F_PAIR_OK, RF_PAIRING, f, body, sizeof(body)) >= 0) {
                memset(&p->kek, 0, sizeof(p->kek));
                p->have_kek = false;
                start_hello(p, now);
                p->cb->pair_done(p->ctx);
                return true;
            }
        }
        return false;
    default:
        return false;
    }
}

void rf_ptx_result(struct rf_ptx *p, int64_t now, const uint8_t *reply) {
    if (p->state == RF_PTX_OFF || (reply && on_reply(p, now, reply))) {
        return;
    }
    p->n_fail++;
    if (p->fail_since == 0) {
        p->fail_since = now;
    }
    if (p->fails < 255) {
        p->fails++;
    }
    /* 通信を再開する前後だけ左の押下状態をこまめに通知します。 */
    if (p->station == RF_LEFT && p->up && p->fails == LINKED_TRIES) {
        p->recovery_until = now + RF_ACTIVE_US;
    }
    p->not_before = now + backoff(p);

    if (p->state == RF_PTX_LINKED) {
        /* 左右の衝突でもここへ来るので、元のチャネルを 1 回おきに試しながら他を探す。
         * ドングルが移ったことを知らせる ACK を逃した場合に備え、知らされていた移り先から試す */
        if (p->fails == RF_SAME_CHAN_TRIES) {
            p->home = p->sweep = p->chan;
        }
        if (p->fails >= RF_SAME_CHAN_TRIES) {
            uint8_t k = p->fails - RF_SAME_CHAN_TRIES;
            if (k % 2) {
                p->chan = p->home;
            } else if (k == 0 && p->alt < RF_CHANNELS && p->alt != p->home) {
                p->chan = p->alt;
            } else {
                p->sweep = (uint8_t)((p->sweep + 1) % RF_CHANNELS);
                p->chan = p->sweep;
            }
        }
        if (p->fails >= LINKED_TRIES) {
            /* ドングルが再起動してセッションを失った可能性がある。切断扱いは時間で決める */
            start_hello(p, now);
        }
        return;
    }

    next_chan(p);
    if (p->burst_left && --p->burst_left == 0) {
        int64_t age = now - p->stage_start;
        p->burst_end = now;
        /* まだ切断と判断していない間(300ms)は休まずに探す */
        bool brief = p->state == RF_PTX_PAIR && p->resume_after_pair; /* 時間が限られている */
        p->burst_at = now + (p->up           ? 0
                             : brief          ? BURST_PAUSE_US
                             : age < 3000000  ? BURST_PAUSE_US
                             : age < 30000000 ? 500000
                                              : 2000000);
    }
}
