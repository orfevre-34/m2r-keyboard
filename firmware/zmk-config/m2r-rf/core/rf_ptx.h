/*
 * 左右のキーボード側(PTX)の状態機械。無線の操作はせず、いつ・何を送るかだけを決める。
 *
 *   無線側の使い方:
 *     t = rf_ptx_next(p, now)               次に送る時刻(now 以下なら今すぐ)
 *     n = rf_ptx_build(p, now, frame)       送るフレームを作る。rf_ptx_channel / station で宛先を得る
 *     rf_ptx_result(p, now, reply or NULL)  返信、または返信なし
 *   以上は 1 つの割り込み優先度からだけ呼ぶ。
 */
#pragma once

#include "rf_proto.h"

enum rf_ptx_state { RF_PTX_OFF, RF_PTX_PAIR, RF_PTX_HELLO, RF_PTX_LINKED };

/* 右のポーリング間隔。左の遅延と右の消費電流の両方から決めた(RF.md) */
#define RF_POLL_ACTIVE_US 3000
#define RF_POLL_RELAX_US 8000
#define RF_POLL_IDLE_US 30000
#define RF_ACTIVE_US 2000000
#define RF_RELAX_US 30000000
/* 左の生存確認。キーを押している間は短くする */
#define RF_RECOVERY_HELD_US 16000
#define RF_KEEPALIVE_HELD_US 50000
#define RF_KEEPALIVE_US 1000000
/* ファームウェアの更新中は、左も右と同じ間隔で受け取りに行く。最後の受信からこの時間だけ続ける */
#define RF_OTA_FAST_US 2000000

struct rf_ptx_cb {
    /* true: 新しいセッションが始まった(現在の状態を積み直す)。false: 切断 */
    void (*link)(void *ctx, bool up);
    void (*record)(void *ctx, const struct rf_rec *r);
    void (*usb)(void *ctx, bool ready);
    /* ペアリング: 相手の公開鍵を受け取った / 鍵の受け渡しが終わった */
    void (*pair_peer)(void *ctx, const uint8_t pub[RF_PUB_LEN]);
    void (*pair_done)(void *ctx);
};

struct rf_ptx {
    const struct rf_ptx_cb *cb;
    void *ctx;
    struct rf_net net;
    struct rf_session s;
    struct rf_arq arq;
    int64_t last_ok, fail_since, last_activity, not_before, burst_at, burst_end, stage_start, ack_at;
    int64_t recovery_until;
    int64_t fast_until, promised; /* promised は、最後の DATA でドングルに知らせた次の送信までの時間 */
    uint32_t prng;
    uint8_t station, state, chan, home, sweep, fails, burst_left;
    uint8_t alt; /* ドングルが次に移る予定のチャネル(ACK で知らされる)。RF_CHANNELS 以上なら不明 */
    bool up, usb, peer, held, have_r, resume;
    uint8_t r[8];
    /* ペアリング */
    uint8_t pub[RF_PUB_LEN], net_key[RF_KEY_LEN];
    struct rf_session kek;
    bool have_kek, pair_peer_ok;
    int64_t pair_until;
    bool resume_after_pair;
    /* 診断用 */
    uint32_t n_tx, n_fail, n_session;
};

void rf_ptx_init(struct rf_ptx *p, uint8_t station, const struct rf_ptx_cb *cb, void *ctx,
                 uint32_t seed);
void rf_ptx_start(struct rf_ptx *p, const uint8_t net_key[RF_KEY_LEN], int64_t now);
void rf_ptx_stop(struct rf_ptx *p);
/* 別の鍵のドングルへ移る。いまの接続は切断として扱い、送信待ちは次のドングルへ持ち越さない */
void rf_ptx_switch(struct rf_ptx *p, const uint8_t net_key[RF_KEY_LEN], int64_t now);
/* 時間内に終わらなければ、resume が true のとき通常の接続へ戻る */
void rf_ptx_pair(struct rf_ptx *p, const uint8_t net_key[RF_KEY_LEN], const uint8_t pub[RF_PUB_LEN],
                 int64_t now, int64_t duration, bool resume);
void rf_ptx_pair_kek(struct rf_ptx *p, const uint8_t kek[RF_KEY_LEN]);

void rf_ptx_push(struct rf_ptx *p, uint8_t type, const void *data, uint8_t len, int64_t now);
void rf_ptx_activity(struct rf_ptx *p, int64_t now);

int64_t rf_ptx_next(struct rf_ptx *p, int64_t now);
size_t rf_ptx_build(struct rf_ptx *p, int64_t now, uint8_t *frame);
void rf_ptx_result(struct rf_ptx *p, int64_t now, const uint8_t *reply);

/* 受け取ったレコードの受領が、ドングルに届いたか。届く前にほかのドングルへ移ると、戻ったときに
 * 同じレコードをもう一度受け取る */
static inline bool rf_ptx_acked(const struct rf_ptx *p) { return !p->up || p->ack_at == 0; }

static inline uint8_t rf_ptx_station(const struct rf_ptx *p) {
    return p->state == RF_PTX_PAIR ? RF_PAIRING : p->station;
}
