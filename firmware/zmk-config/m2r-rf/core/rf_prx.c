#include "rf_prx.h"
#include "rf_ptx.h" /* RF_POLL_ACTIVE_US */

#include <string.h>

#define DWELL_US 25000 /* PTX が全チャネルを 2 周試す間に 1 度は重なる長さ */
/* 右は、往復の約 4 割以上が失われる状態が続いたら移る。それ未満の損失と左右の衝突は再送で足りる。
 * 左は、外部の干渉で左だけが失うことがある(実測)ので、左の損失でも移る。ただし左は右との衝突で
 * 1〜2 回失敗することが多く、これはチャネルを変えても減らない。そこで、探し始めるほど続けて失敗した
 * 送信(RF_SAME_CHAN_TRIES 回以上)の割合を見る。衝突だけなら約 5%(全チャネルで 1 割失っても約 13%)、
 * 干渉のあるチャネルでは 5 割を超える(模擬実行)。3 割 3 分を超える状態が続くと増えていく */
#define LOSS_HOP_RIGHT 40
#define LOSS_HOP_LEFT 16
#define LEFT_RUN_WEIGHT 2
/* 損失で離れたチャネルには、しばらく戻らない。同じチャネルで繰り返したら倍にしていく */
#define AVOID_US 10000000
#define STRIKES_MAX 5
#define STRIKES_FORGET_US 600000000
/* 受信が途絶えて探す間は、同じチャネルを続けて選ばず、全チャネルを回る */
#define SEARCH_AVOID_US (RF_CHANNELS * DWELL_US)
/* 雑音の測定は 20ms に 1 回、他のチャネルを順に 1 つずつ。各チャネルを約 0.14 秒ごとに測る */
#define SCAN_US 20000
#define NOISE_UNKNOWN (-90 * 16)
#define NOISE_AVOIDED (100 * 16) /* どの雑音よりも悪く見る */
#define NEXT_MARGIN (3 * 16)     /* 知らせ済みの移り先を変えるのは、3dB 以上良いときだけ */

#define ST_BIT(st) ((uint8_t)(1u << (st)))

static uint8_t hop_limit(uint8_t st) { return st == RF_LEFT ? LOSS_HOP_LEFT : LOSS_HOP_RIGHT; }

/* 小さいほど良い。避けている間は、避ける期間が早く終わるものから使う */
static int32_t score(const struct rf_prx *p, uint8_t c, int64_t now) {
    int32_t s = p->noise[c] ? p->noise[c] : NOISE_UNKNOWN;
    if (now < p->avoid_until[c]) {
        s += NOISE_AVOIDED + (int32_t)((p->avoid_until[c] - now) / 100000);
    }
    return s;
}

/* いまのチャネルを除いて最も良いもの。同じなら番号順で次のもの */
static uint8_t best(const struct rf_prx *p, int64_t now) {
    uint8_t b = (uint8_t)((p->chan + 1) % RF_CHANNELS);
    int32_t bs = score(p, b, now);
    for (uint8_t i = 2; i < RF_CHANNELS; i++) {
        uint8_t c = (uint8_t)((p->chan + i) % RF_CHANNELS);
        int32_t s = score(p, c, now);
        if (s < bs) {
            b = c;
            bs = s;
        }
    }
    return b;
}

/* 知らせている移り先を見直す。左は約 1 秒ごとにしか聞かないので、頻繁には変えない */
static void update_next(struct rf_prx *p, int64_t now) {
    uint8_t b = best(p, now);
    if (p->next == p->chan || score(p, b, now) + NEXT_MARGIN < score(p, p->next, now)) {
        p->next = b;
    }
}

/* 知らせておいた移り先へ移る。bad なら、離れるチャネルをしばらく使わない */
static void hop(struct rf_prx *p, int64_t now, bool bad) {
    uint8_t from = p->chan;
    int64_t until;

    if (bad) {
        if (now - p->avoid_until[from] > STRIKES_FORGET_US) {
            p->strikes[from] = 0;
        }
        if (p->strikes[from] < STRIKES_MAX) {
            p->strikes[from]++;
        }
        until = now + ((int64_t)AVOID_US << (p->strikes[from] - 1));
    } else {
        until = now + SEARCH_AVOID_US;
    }
    if (p->avoid_until[from] < until) {
        p->avoid_until[from] = until;
    }
    if (p->next == from) {
        update_next(p, now);
    }
    p->chan = p->next;
    p->next = best(p, now);
    memset(p->loss, 0, sizeof(p->loss));
    p->hop_why = 0;
    /* 移ったことを知らずに古いチャネルで失敗した分は、新しいチャネルの損失に数えない */
    p->fresh = ST_BIT(RF_LEFT) | ST_BIT(RF_RIGHT);
}

void rf_prx_init(struct rf_prx *p, const struct rf_prx_cb *cb, void *ctx) {
    memset(p, 0, sizeof(*p));
    p->cb = cb;
    p->ctx = ctx;
    p->next = 1;
}

int rf_prx_scan(struct rf_prx *p, int64_t now) {
    if (!p->have_net || p->pairing || now < p->scan_at) {
        return -1;
    }
    p->scan_at = now + SCAN_US;
    p->scan = (uint8_t)((p->scan + 1) % RF_CHANNELS);
    if (p->scan == p->chan) {
        p->scan = (uint8_t)((p->scan + 1) % RF_CHANNELS);
    }
    return p->scan;
}

void rf_prx_noise(struct rf_prx *p, int64_t now, uint8_t c, int dbm) {
    int16_t v = (int16_t)((dbm < -127 ? -127 : dbm > -1 ? -1 : dbm) * 16);

    if (c >= RF_CHANNELS) {
        return;
    }
    /* 1 回の測定は一瞬なので、干渉が出ている時間の割合が平均に表れる */
    p->noise[c] = p->noise[c] ? (int16_t)(p->noise[c] + (v - p->noise[c]) / 16) : v;
    update_next(p, now);
}

void rf_prx_set_net(struct rf_prx *p, const uint8_t net_key[RF_KEY_LEN]) {
    rf_net_init(&p->net, net_key);
    p->have_net = true;
    for (int i = 1; i < 3; i++) {
        p->st[i].act_ok = p->st[i].pend_ok = false;
    }
}

void rf_prx_pair_open(struct rf_prx *p, const uint8_t pub[RF_PUB_LEN], int64_t until) {
    memcpy(p->pub, pub, RF_PUB_LEN);
    p->have_kek = p->peer_ok = false;
    p->pair_until = until;
    p->pairing = true;
}

void rf_prx_pair_kek(struct rf_prx *p, const uint8_t kek[RF_KEY_LEN]) {
    memcpy(p->kek.key, kek, RF_KEY_LEN);
    p->have_kek = true;
}

static void to_right(struct rf_prx *p, uint8_t type, const void *d, uint8_t len, int64_t now,
                     uint16_t age) {
    if (p->st[RF_RIGHT].up) { /* 右がいない間の打鍵は、後から入力されないように捨てる */
        rf_queue_push(&p->st[RF_RIGHT].arq.q, type, d, len, now, age);
    }
}

static void send_host(struct rf_prx *p, int64_t now) {
    if (p->host.epoch) {
        to_right(p, RF_REC_HOST, &p->host, sizeof(p->host), now, 0);
    }
}

void rf_prx_host(struct rf_prx *p, int64_t now, uint16_t epoch, uint8_t os) {
    p->host.epoch = epoch;
    p->host.os = os;
    send_host(p, now);
}

/* 送信待ちがこれより多ければ受け付けない。多く溜めると、右へ中継する左の打鍵がその分だけ遅れる */
#define OTA_QUEUE 3

bool rf_prx_ota(struct rf_prx *p, int64_t now, uint8_t st, const uint8_t *data, uint8_t len) {
    if (st < RF_LEFT || st > RF_RIGHT || !p->st[st].up || len > RF_REC_MAX ||
        p->st[st].arq.q.count >= OTA_QUEUE) {
        return false;
    }
    rf_queue_push(&p->st[st].arq.q, RF_REC_OTA, data, len, now, 0);
    return true;
}

static void station_down(struct rf_prx *p, uint8_t st, int64_t now) {
    struct rf_prx_station *s = &p->st[st];
    uint8_t zero = 0;

    /* セッションも捨てる。相手は HELLO からやり直すので、必ず現在の状態が送られてくる */
    s->up = s->act_ok = false;
    rf_arq_reset(&s->arq, false);
    if (st == RF_LEFT) {
        memset(p->left_keys, 0, sizeof(p->left_keys));
        to_right(p, RF_REC_LEFT_LINK, &zero, 1, now, 0);
    } else {
        p->cb->right_down(p->ctx);
    }
}

static void station_new_session(struct rf_prx *p, uint8_t st, bool resume, int64_t now) {
    struct rf_prx_station *s = &p->st[st];
    uint8_t one = 1;

    s->act = s->pend;
    s->act_ok = true;
    s->pend_ok = false;
    s->restart = resume && !s->up;
    if (!(resume && s->up)) {
        rf_arq_reset(&s->arq, s->up);
    }
    if (st == RF_LEFT) {
        if (!s->up) {
            to_right(p, RF_REC_LEFT_LINK, &one, 1, now, 0);
        }
        if (p->mode_pending) {
            rf_queue_push(&s->arq.q, RF_REC_MODE_BLE, NULL, 0, now, 0);
        }
        s->up = true;
    } else {
        if (!s->up) {
            p->mode_pending = false; /* 右が ESB で起動し直したので、古い指示は取り消す */
        }
        s->up = true;
        send_host(p, now); /* Console の中継より先に届ける。古い右は読み飛ばす */
        one = p->st[RF_LEFT].up;
        to_right(p, RF_REC_LEFT_LINK, &one, 1, now, 0);
        if (p->st[RF_LEFT].up) {
            to_right(p, RF_REC_BATTERY, &p->left_battery, 1, now, 0);
            to_right(p, RF_REC_KEYS, p->left_keys, p->left_keys_len, now, 0);
        }
    }
}

static void deliver(struct rf_prx *p, uint8_t st, const struct rf_rec *r, int64_t now) {
    if (r->type == RF_REC_OTA_STATE) {
        if (p->cb->ota) {
            p->cb->ota(p->ctx, st, r);
        }
        return;
    }
    if (st == RF_LEFT) {
        switch (r->type) {
        case RF_REC_KEYS:
            if (r->len > RF_LEFT_KEYS_MAX) {
                return;
            }
            memcpy(p->left_keys, r->data, r->len);
            p->left_keys_len = r->len;
            break;
        case RF_REC_BATTERY:
            p->left_battery = r->data[0];
            break;
        case RF_REC_SENSOR:
            break;
        case RF_REC_MODE_BLE:
            p->mode_pending = false;
            break;
        default:
            return;
        }
        to_right(p, r->type, r->data, r->len, now, r->age);
        return;
    }

    switch (r->type) {
    case RF_REC_MODE_BLE:
        p->mode_pending = true;
        /* fallthrough */
    case RF_REC_CMD:
        if (p->st[RF_LEFT].up) {
            rf_queue_push(&p->st[RF_LEFT].arq.q, r->type, r->data, r->len, now, r->age);
        }
        break;
    case RF_REC_BATTERY:
        p->right_battery = r->data[0];
        p->right_battery_ok = true;
        break;
    case RF_REC_KBD:
    case RF_REC_CONSUMER:
    case RF_REC_MOUSE:
    case RF_REC_LIVE:
    case RF_REC_LAYER:
    case RF_REC_STAT:
        p->cb->record(p->ctx, r);
        break;
    }
}

static size_t on_data(struct rf_prx *p, uint8_t st, const uint8_t *f, uint8_t *reply,
                      int64_t now) {
    struct rf_prx_station *s = &p->st[st];
    uint8_t body[RF_BODY_MAX];
    struct rf_rec rec;
    int n = -1;

    if (s->act_ok) {
        n = rf_open(&s->act, RF_F_DATA, st, f, body, sizeof(body));
    }
    if (n < 0 && s->pend_ok) {
        n = rf_open(&s->pend, RF_F_DATA, st, f, body, sizeof(body));
        if (n >= 0) {
            station_new_session(p, st, body[0] & RF_DATA_RESUME, now);
        }
    }
    if (n < RF_BODY_HDR) {
        p->n_bad++;
        return 0;
    }

    int64_t hint = (int64_t)body[3] * RF_HINT_UNIT_US;
    uint8_t retries = body[0] & RF_DATA_RETRIES;
    s->last_rx = now;
    s->timeout = 3 * hint + 200000 > RF_LINK_TIMEOUT_US ? 3 * hint + 200000 : RF_LINK_TIMEOUT_US;
    if (body[0] & RF_DATA_HELD) {
        s->timeout = RF_LINK_TIMEOUT_US;
    }
    p->n_retry += retries;

    /* 右がいるときは右の間隔だけで、いまのチャネルに留まるかを決める */
    if (st == RF_RIGHT || !p->st[RF_RIGHT].up) {
        p->hold_until = now + 2 * hint + 12000;
    }
    if (st == RF_LEFT) {
        p->left_fast = body[3] == RF_POLL_ACTIVE_US / RF_HINT_UNIT_US + 1;
    }
    if (p->fresh & ST_BIT(st)) {
        p->fresh &= (uint8_t)~ST_BIT(st);
    } else if (!(p->left_fast && p->st[RF_LEFT].up)) {
        /* 左の更新中は、左も右と同じ間隔で送るので衝突が増える。チャネルを変えても減らないので数えない */
        int16_t add = st == RF_RIGHT                     ? (retries ? retries : -1)
                      : retries >= RF_SAME_CHAN_TRIES ? LEFT_RUN_WEIGHT
                                                         : -1;
        p->loss[st] = (int16_t)(p->loss[st] + add);
        if (p->loss[st] < 0) {
            p->loss[st] = 0;
        }
        if (p->loss[st] >= hop_limit(st)) {
            p->hop_why |= ST_BIT(st);
        }
    }

    uint8_t flags = p->usb_ready ? RF_ACK_USB : 0;
    if (p->st[st == RF_LEFT ? RF_RIGHT : RF_LEFT].up) {
        flags |= RF_ACK_PEER;
    }
    if (!(body[0] & RF_DATA_RESUME)) {
        s->restart = false;
    }
    if (s->restart) {
        flags |= RF_ACK_RESTART; /* 相手が番号をやり直すまで、番号を信用せず受領もしない */
        body[1] = 0;
    } else {
        rf_arq_acked(&s->arq, body[2]);
    }
    if (body[1] && st == RF_RIGHT && !p->cb->room(p->ctx)) {
        flags |= RF_ACK_BUSY; /* 受領しない。右のキューで合算されて後で届く */
    } else if (rf_arq_accept(&s->arq, body[1])) {
        const uint8_t *b = &body[RF_BODY_HDR];
        int left = n - RF_BODY_HDR, m;
        while ((m = rf_rec_decode(b, (size_t)left, &rec)) > 0) {
            rec.age += RF_HOP_US / RF_AGE_UNIT_US;
            deliver(p, st, &rec, now);
            b += m;
            left -= m;
        }
    }

    /* 損失が多ければ、この ACK で新しいチャネルを知らせてから移る。左の損失で移るときは、右からの
     * 次の DATA を待って右への ACK で知らせる(右は ACK を受け取りやすく、右が途切れなければ
     * 待ち受けを続けられる)。ACK を逃した側は、前もって知らせた移り先を最初に試すので見つかる */
    if (p->hop_why && (st == RF_RIGHT || !p->st[RF_RIGHT].up)) {
        if (now < p->avoid_until[p->next]) {
            /* 移り先も、最近損失で離れたチャネルしかない。どこも同じように悪いので、移って探させる
             * 手間を増やさずに留まる。避ける期間が切れたら、また移れるようになる */
            memset(p->loss, 0, sizeof(p->loss));
            p->hop_why = 0;
        } else {
            p->n_hop++;
            p->n_hop_left += (p->hop_why & ST_BIT(RF_LEFT)) != 0;
            hop(p, now, true);
        }
    }

    body[0] = flags | RF_ACK_NEXT | (uint8_t)(p->next << RF_ACK_NEXT_SHIFT);
    size_t len = rf_arq_fill(&s->arq, &body[1], &body[RF_BODY_HDR], now);
    body[2] = s->arq.rx_seq;
    body[3] = p->chan;
    return rf_seal(&s->act, RF_F_ACK, st, body, RF_BODY_HDR + len, reply);
}

static size_t on_pair(struct rf_prx *p, const uint8_t *f, uint8_t *reply, int64_t now) {
    uint8_t body[RF_KEY_LEN];

    if (!p->pairing) {
        return 0;
    }
    if (f[0] == RF_F_PAIR_REQ && f[1] == RF_PUB_LEN) {
        /* 最初の相手だけを受け付ける。相手が途中で消えたら 10 秒で受け付け直す */
        if (!p->peer_ok || now - p->peer_at > 10000000) {
            memcpy(p->peer, &f[2], RF_PUB_LEN);
            p->peer_ok = true;
            p->peer_at = now;
            p->have_kek = false;
            p->cb->pair_peer(p->ctx, p->peer);
        } else if (memcmp(p->peer, &f[2], RF_PUB_LEN) != 0) {
            return 0;
        }
        p->hold_until = now + 2000000;
        reply[0] = RF_F_PAIR_RSP;
        reply[1] = RF_PUB_LEN;
        memcpy(&reply[2], p->pub, RF_PUB_LEN);
        return RF_HDR_LEN + RF_PUB_LEN;
    }
    if (f[0] == RF_F_PAIR_KEY && p->have_kek) {
        p->kek.rx = 0;
        if (rf_open(&p->kek, RF_F_PAIR_KEY, RF_PAIRING, f, body, sizeof(body)) != RF_KEY_LEN) {
            return 0;
        }
        rf_prx_set_net(p, body);
        p->cb->pair_done(p->ctx, body);
        /* 返信が失われたときに答え直せるよう、少しだけ開けておく */
        p->pair_until = now + 3000000;
        p->hold_until = now + 100000;
        p->kek.tx = 0;
        return rf_seal(&p->kek, RF_F_PAIR_OK, RF_PAIRING, NULL, 0, reply);
    }
    return 0;
}

size_t rf_prx_frame(struct rf_prx *p, int64_t now, uint8_t st, const uint8_t *f, uint8_t *reply) {
    uint8_t r[8], d[8];

    p->n_rx++;
    if (st == RF_PAIRING) {
        return on_pair(p, f, reply, now);
    }
    if (st > RF_RIGHT || !p->have_net) {
        return 0;
    }
    if (f[0] == RF_F_DATA) {
        return on_data(p, st, f, reply, now);
    }
    if (f[0] == RF_F_HELLO && rf_check_hello(&p->net, st, f, r) && rf_random(d, sizeof(d))) {
        /* つながっていた相手が、送り直しを使い切って HELLO からやり直した。次の DATA で移る。
         * 移ったことを知らずに探していた場合は数えない */
        if (p->st[st].up && !(p->fresh & ST_BIT(st))) {
            p->hop_why |= ST_BIT(st);
        }
        /* 古い HELLO の再送でも今のセッションは壊さない。新しい鍵で DATA が届いてから切り替える */
        rf_session_init(&p->st[st].pend, &p->net, st, r, d);
        p->st[st].pend_ok = true;
        if (p->hold_until < now + 20000) {
            p->hold_until = now + 20000;
        }
        return rf_make_welcome(&p->net, st, r, d, reply);
    }
    p->n_bad++;
    return 0;
}

int64_t rf_prx_tick(struct rf_prx *p, int64_t now) {
    int64_t next = now + 100000;

    if (p->pairing && now >= p->pair_until) {
        p->pairing = false;
        memset(&p->kek, 0, sizeof(p->kek));
    }
    for (uint8_t st = RF_LEFT; st <= RF_RIGHT; st++) {
        struct rf_prx_station *s = &p->st[st];
        if (s->up) {
            if (now - s->last_rx > s->timeout) {
                station_down(p, st, now);
            } else if (s->last_rx + s->timeout + 1 < next) {
                next = s->last_rx + s->timeout + 1;
            }
        }
    }
    /* 来るはずのフレームが来なければ、チャネルが塞がれたとみなして良い順に変えていく */
    if (now >= p->hold_until) {
        if (now >= p->dwell_until) {
            p->n_search++;
            hop(p, now, false);
            p->dwell_until = now + DWELL_US;
        }
        return p->dwell_until < next ? p->dwell_until : next;
    }
    return p->hold_until < next ? p->hold_until : next;
}
