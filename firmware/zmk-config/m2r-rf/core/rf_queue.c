#include "rf_queue.h"

#include <string.h>

void rf_queue_reset(struct rf_queue *q) { q->head = q->count = q->inflight = 0; }

struct rf_rec *rf_queue_at(struct rf_queue *q, uint8_t i) {
    return &q->r[(q->head + i) % RF_QUEUE_LEN];
}

void rf_queue_pop(struct rf_queue *q, uint8_t n) {
    q->head = (uint8_t)((q->head + n) % RF_QUEUE_LEN);
    q->count -= n;
    q->inflight = q->inflight > n ? q->inflight - n : 0;
}

/* from の差分を into へ足す。足せないとき(型・ボタンが違う、桁あふれ)は false */
static bool merge(struct rf_rec *into, const uint8_t *from, uint8_t type, bool force) {
    if (into->type != type) {
        return false;
    }
    if (type == RF_REC_MOUSE) {
        struct rf_mouse a, b;
        memcpy(&a, into->data, sizeof(a));
        memcpy(&b, from, sizeof(b));
        if (a.buttons != b.buttons && !force) {
            return false;
        }
        for (int i = 0; i < 4; i++) {
            int32_t s = (int32_t)a.d[i] + b.d[i];
            if (s > INT16_MAX || s < INT16_MIN) {
                if (!force) {
                    return false;
                }
                s = s > 0 ? INT16_MAX : INT16_MIN;
            }
            a.d[i] = (int16_t)s;
        }
        memcpy(into->data, &a, sizeof(a));
        return true;
    }
    if (type == RF_REC_SENSOR) {
        struct rf_sensor a, b;
        memcpy(&a, into->data, sizeof(a));
        memcpy(&b, from, sizeof(b));
        if (a.index != b.index || a.channel != b.channel) {
            return false;
        }
        a.v[0] += b.v[0];
        a.v[1] += b.v[1];
        memcpy(into->data, &a, sizeof(a));
        return true;
    }
    return false;
}

static void drop_oldest(struct rf_queue *q) {
    /* 受領待ちの分を除いた最古を消し、以降を 1 つずつ詰める */
    struct rf_rec *old = rf_queue_at(q, q->inflight);
    for (uint8_t i = q->inflight + 1; i < q->count; i++) {
        if (merge(rf_queue_at(q, i), old->data, old->type, true)) {
            break;
        }
    }
    for (uint8_t i = q->inflight; i + 1 < q->count; i++) {
        *rf_queue_at(q, i) = *rf_queue_at(q, i + 1);
    }
    q->count--;
    q->dropped++;
}

void rf_queue_push(struct rf_queue *q, uint8_t type, const void *data, uint8_t len, int64_t now,
                   uint16_t age) {
    if (len > RF_REC_MAX) {
        return;
    }
    if (q->count > q->inflight && merge(rf_queue_at(q, q->count - 1), data, type, false)) {
        return;
    }
    if (q->count == RF_QUEUE_LEN) {
        drop_oldest(q);
    }
    struct rf_rec *r = rf_queue_at(q, q->count++);
    r->type = type;
    r->len = len;
    r->age = age;
    r->t = now;
    if (len) {
        memcpy(r->data, data, len);
    }
}

size_t rf_queue_encode(struct rf_queue *q, uint8_t *buf, size_t max, int64_t now) {
    size_t n = 0;
    uint8_t limit = q->inflight ? q->inflight : q->count;
    uint8_t i;

    for (i = 0; i < limit; i++) {
        struct rf_rec *r = rf_queue_at(q, i);
        if (n + RF_REC_HDR + r->len > max) {
            break;
        }
        int64_t age = r->age + (now - r->t) / RF_AGE_UNIT_US;
        if (age > UINT16_MAX) {
            age = UINT16_MAX;
        }
        buf[n++] = r->type;
        buf[n++] = r->len;
        buf[n++] = (uint8_t)age;
        buf[n++] = (uint8_t)(age >> 8);
        memcpy(&buf[n], r->data, r->len);
        n += r->len;
    }
    q->inflight = i;
    return n;
}

int rf_rec_decode(const uint8_t *buf, size_t len, struct rf_rec *out) {
    if (len == 0) {
        return 0;
    }
    if (len < RF_REC_HDR || buf[1] > RF_REC_MAX || len < (size_t)RF_REC_HDR + buf[1]) {
        return -1;
    }
    out->type = buf[0];
    out->len = buf[1];
    out->age = (uint16_t)(buf[2] | (buf[3] << 8));
    memset(out->data, 0, sizeof(out->data));
    memcpy(out->data, &buf[RF_REC_HDR], out->len);
    return RF_REC_HDR + out->len;
}
