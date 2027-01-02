#pragma once

#include <string.h>
#include "rf_queue.h"

/* 左の中継にかかる数 ms の間だけ右の入力を保留します。 */
#define RF_ORDER_MS 6
struct rf_local_key {
    int64_t at;
    uint32_t pos;
    bool down;
};
struct rf_order {
    struct rf_local_key keys[16];
    uint8_t count;
};

static inline int64_t rf_left_time(int64_t received_us, uint16_t age) {
    return (received_us - (int64_t)age * RF_AGE_UNIT_US) / 1000;
}

static inline bool rf_order_pop(struct rf_order *q, int64_t through, struct rf_local_key *key) {
    if (!q->count || q->keys[0].at > through) {
        return false;
    }
    *key = q->keys[0];
    q->count--;
    memmove(q->keys, q->keys + 1, q->count * sizeof(*key));
    return true;
}
