/*
 * ドングル側(PRX)の状態機械。左右のセッション、左から右への中継、チャネルの選択を受け持つ。
 *
 *   無線側の使い方:
 *     n = rf_prx_frame(p, now, station, frame, reply)  受信したフレームを渡し、返信を得る(0 なら返信なし)
 *     t = rf_prx_tick(p, now)                          時間切れの処理。次に呼ぶ時刻を返す
 *     p->chan が変わっていたら受信チャネルを変える
 *     c = rf_prx_scan(p, now)                          ACK を送り終えた直後に呼ぶ。0 以上なら、
 *     rf_prx_noise(p, now, c, dBm)                     そのチャネルの雑音を測って渡す
 *
 * チャネル: 左右どちらかの損失が続いたら移る(左の損失で移るときは、右への ACK で知らせてから)。
 * 移り先は、雑音の測定と過去の損失から最も良いものを選び、ACK で前もって知らせておく。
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
    /* 左右からのファームウェア更新の状態。NULL なら読み飛ばす */
    void (*ota)(void *ctx, uint8_t station, const struct rf_rec *r);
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
    int64_t hold_until, dwell_until, scan_at;
    uint8_t chan, next, scan;
    int16_t loss[3];       /* [station] 再送が多いほど増え、一度で届くと減る */
    uint8_t hop_why, fresh; /* 移る理由になった局 / 移ってからまだ DATA が届いていない局(ビット集合) */
    /* チャネルごとの記録 */
    int16_t noise[RF_CHANNELS]; /* 雑音の強さ(dBm の 16 倍)の移動平均。0 は未測定 */
    int64_t avoid_until[RF_CHANNELS];
    uint8_t strikes[RF_CHANNELS];
    bool have_net, usb_ready, mode_pending;
    bool left_fast; /* 左がファームウェアの更新中で、短い間隔で送っている */
    uint8_t left_keys[RF_LEFT_KEYS_MAX], left_keys_len, left_battery;
    uint8_t right_battery; /* right_battery_ok なら有効 */
    bool right_battery_ok;
    struct rf_host host; /* 右がつながるたびに送る */
    /* ペアリング */
    bool pairing, have_kek, peer_ok;
    int64_t pair_until, peer_at;
    uint8_t pub[RF_PUB_LEN], peer[RF_PUB_LEN];
    struct rf_session kek;
    /* 診断用。n_hop は損失で移った回数、n_hop_left はそのうち左の損失によるもの、
     * n_search は右からの受信が途絶えて移った回数 */
    uint32_t n_rx, n_bad, n_hop, n_retry, n_hop_left, n_search;
};

void rf_prx_init(struct rf_prx *p, const struct rf_prx_cb *cb, void *ctx);
void rf_prx_set_net(struct rf_prx *p, const uint8_t net_key[RF_KEY_LEN]);
void rf_prx_pair_open(struct rf_prx *p, const uint8_t pub[RF_PUB_LEN], int64_t until);
void rf_prx_pair_kek(struct rf_prx *p, const uint8_t kek[RF_KEY_LEN]);
/* PC の OS の推定を右へ知らせる。右がいなければ、つながったときに送る */
void rf_prx_host(struct rf_prx *p, int64_t now, uint16_t epoch, uint8_t os);
/* ファームウェア更新のレコードを左右へ送る。相手がいないか、送信待ちが多ければ false */
bool rf_prx_ota(struct rf_prx *p, int64_t now, uint8_t station, const uint8_t *data, uint8_t len);
size_t rf_prx_frame(struct rf_prx *p, int64_t now, uint8_t station, const uint8_t *f,
                    uint8_t *reply);
int64_t rf_prx_tick(struct rf_prx *p, int64_t now);
int rf_prx_scan(struct rf_prx *p, int64_t now);
void rf_prx_noise(struct rf_prx *p, int64_t now, uint8_t chan, int dbm);
