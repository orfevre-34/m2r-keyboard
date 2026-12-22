/*
 * ドングル側(PRX)の状態機械。左右のセッション、左から右への中継、チャネルの選択を受け持つ。
 *
 *   無線側の使い方:
 *     n = rf_prx_frame(p, now, station, frame, reply)  受信したフレームを渡し、返信を得る(0 なら返信なし)
 *     t = rf_prx_tick(p, now)                          時間切れの処理。次に呼ぶ時刻を返す
 *     p->chan が変わっていたら受信チャネルを変える
 */
#pragma once

#include "rf_proto.h"

#define RF_LEFT_KEYS_MAX 8

struct rf_prx_cb {
    /* 右のレコード(HID レポートと統計)。受け取る余裕がなければ room が false を返す */
    bool (*room)(void *ctx);
    void (*record)(void *ctx, const struct rf_rec *r);
    /* 右の切断。押しっぱなしを防ぐため、PC へ全解放を送る */
    void (*right_down)(void *ctx);
    void (*pair_peer)(void *ctx, const uint8_t pub[RF_PUB_LEN]);
    void (*pair_done)(void *ctx, const uint8_t net_key[RF_KEY_LEN]);
};

struct rf_prx_station {
    struct rf_session act, pend;
    struct rf_arq arq;
    int64_t last_rx, timeout;
    bool act_ok, pend_ok, up, restart;
};

struct rf_prx {
    const struct rf_prx_cb *cb;
    void *ctx;
    struct rf_net net;
    struct rf_prx_station st[3];
    int64_t hold_until, dwell_until;
    uint8_t chan;
    int16_t loss;
    bool have_net, usb_ready, mode_pending;
    uint8_t left_keys[RF_LEFT_KEYS_MAX], left_keys_len, left_battery;
    uint8_t right_battery; /* right_battery_ok なら有効 */
    bool right_battery_ok;
    /* ペアリング */
    bool pairing, have_kek, peer_ok;
    int64_t pair_until, peer_at;
    uint8_t pub[RF_PUB_LEN], peer[RF_PUB_LEN];
    struct rf_session kek;
    /* 診断用 */
    uint32_t n_rx, n_bad, n_hop, n_retry;
};

void rf_prx_init(struct rf_prx *p, const struct rf_prx_cb *cb, void *ctx);
void rf_prx_set_net(struct rf_prx *p, const uint8_t net_key[RF_KEY_LEN]);
void rf_prx_pair_open(struct rf_prx *p, const uint8_t pub[RF_PUB_LEN], int64_t until);
void rf_prx_pair_kek(struct rf_prx *p, const uint8_t kek[RF_KEY_LEN]);
size_t rf_prx_frame(struct rf_prx *p, int64_t now, uint8_t station, const uint8_t *f,
                    uint8_t *reply);
int64_t rf_prx_tick(struct rf_prx *p, int64_t now);
