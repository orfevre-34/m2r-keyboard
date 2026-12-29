/*
 * M2R 無線(2.4GHz 独自方式)のフレーム形式とセッション。設計の説明は firmware/zmk-config/RF.md。
 *
 * フレーム: [種別 1][以降の長さ 1][本体]
 *   HELLO    PTX→PRX: R(8) tag(8)            セッション開始の要求
 *   WELCOME  PRX→PTX: R(8) D(8) tag(8)       D を足してセッション鍵が決まる
 *   DATA     PTX→PRX: ctr(4) 暗号文 mic(8)   暗号文 = [flags][seq][ack][hint] レコード列
 *   ACK      PRX→PTX: ctr(4) 暗号文 mic(8)   暗号文 = [flags][seq][ack][chan] レコード列
 *                                             flags の上位 4 ビットは次に移る予定のチャネル
 *   PAIR_*   ペアリング(P-256 の公開鍵と、共有秘密で暗号化したネットワーク鍵)
 *
 * セッション鍵は再起動や再接続のたびに両者の乱数から作り直すので、カウンターを保存しなくても
 * (鍵, ノンス) の組は再利用されない。受信側はカウンターが増えたフレームだけを受け付ける。
 */
#pragma once

#include "rf_crypto.h"
#include "rf_queue.h"

#define RF_FRAME_MAX 72
#define RF_HDR_LEN 2
#define RF_CTR_LEN 4
#define RF_BODY_HDR 4
#define RF_BODY_MAX (RF_BODY_HDR + RF_BATCH_MAX)
#define RF_NONCE8 8
#define RF_PUB_LEN 64
#define RF_CHANNELS 8

enum rf_station { RF_PAIRING = 0, RF_LEFT = 1, RF_RIGHT = 2 };

enum rf_frame_type {
    RF_F_HELLO = 1,
    RF_F_WELCOME,
    RF_F_DATA,
    RF_F_ACK,
    RF_F_PAIR_REQ,
    RF_F_PAIR_RSP,
    RF_F_PAIR_KEY,
    RF_F_PAIR_OK,
};

/* DATA の flags: 下位 4 ビットは直前の成功からの再送回数 */
#define RF_DATA_RETRIES 0x0f
#define RF_DATA_HELD 0x10
#define RF_DATA_RESUME 0x20 /* 新しいセッションだが、レコードの通し番号は前の続き */
/* ACK の flags */
#define RF_ACK_BUSY 0x01
#define RF_ACK_USB 0x02
#define RF_ACK_RESTART 0x04 /* 続きを知らない(再起動した)ので、通し番号を最初からやり直す */
#define RF_ACK_PEER 0x08    /* もう片方もドングルとつながっている */
/* ビット 4〜6 は、ドングルが次に移る予定のチャネル(RF_ACK_NEXT が立っているときだけ有効)。
 * ACK を逃してドングルを見失ったら、最初にここを試す。古い PTX は知らないビットを無視する */
#define RF_ACK_NEXT 0x80
#define RF_ACK_NEXT_SHIFT 4
_Static_assert(RF_CHANNELS == 8, "移り先は ACK の flags に 3 ビットで入れる");

/* PTX は、同じチャネルでこの回数続けて失敗したら、ドングルが移った可能性を考えて探し始める */
#define RF_SAME_CHAN_TRIES 3
#define RF_HINT_UNIT_US 4000
#define RF_LINK_TIMEOUT_US 300000
/* 1 回の送信(暗号化から受信完了まで)の時間。遅延の統計で各区間に足す */
#define RF_HOP_US 300

/* 2400MHz からのずれ。Wi-Fi の 1 / 6 / 11ch の間を先頭に置き、BLE のアドバタイズ
 * (2402 / 2426 / 2480MHz)と重ねない。どれも 2404〜2479MHz に収まる */
extern const uint8_t rf_channels[RF_CHANNELS];

struct rf_net {
    uint8_t auth[3][RF_KEY_LEN]; /* [station] ハンドシェイクの認証 */
    uint8_t sess[3][RF_KEY_LEN]; /* [station] セッション鍵の導出 */
    uint8_t base[3];             /* 無線アドレスのベース */
    uint8_t prefix[3];           /* [station] */
    uint16_t id;                 /* rf_key_id */
};

struct rf_session {
    uint8_t key[RF_KEY_LEN];
    uint32_t tx, rx;
};

struct rf_arq {
    struct rf_queue q;
    uint8_t tx_seq, rx_seq; /* 1〜255 を巡回する。0 はレコードなし */
};

/* 環境ごとに実装する。割り込みから呼ばれるので待たない。乱数が用意できていなければ false */
bool rf_random(uint8_t *out, size_t len);

void rf_net_init(struct rf_net *n, const uint8_t key[RF_KEY_LEN]);
/* 鍵の短い識別子。M2R Console が、ドングルと番号の対応を鍵を見ずに調べるために使う */
uint16_t rf_key_id(const uint8_t key[RF_KEY_LEN]);

/* ドングルを何台まで登録できるか。m2r_rf の引数で選ぶ */
#define RF_SLOTS 5
/* 左右が持つ 1 つの鍵から、ドングルごとの鍵を作る。1〜4 番のドングルは、ほかの番号の
 * 鍵を計算できない。0 番は元の鍵のままにして 1 台だけの頃のペアリングを引き継ぐので、0 番のドングルだけは
 * 計算できる */
void rf_slot_key(const uint8_t master[RF_KEY_LEN], uint8_t slot, uint8_t key[RF_KEY_LEN]);

size_t rf_make_hello(const struct rf_net *n, uint8_t st, const uint8_t r[8], uint8_t *f);
bool rf_check_hello(const struct rf_net *n, uint8_t st, const uint8_t *f, uint8_t r[8]);
size_t rf_make_welcome(const struct rf_net *n, uint8_t st, const uint8_t r[8], const uint8_t d[8],
                       uint8_t *f);
bool rf_check_welcome(const struct rf_net *n, uint8_t st, const uint8_t *f, const uint8_t r[8],
                      uint8_t d[8]);
void rf_session_init(struct rf_session *s, const struct rf_net *n, uint8_t st, const uint8_t r[8],
                     const uint8_t d[8]);

/* 1 フレームを暗号化する。カウンターを使い切ったら 0 */
size_t rf_seal(struct rf_session *s, uint8_t type, uint8_t st, const uint8_t *body, size_t len,
               uint8_t *f);
/* 認証と再送防止を確かめて復号する。本体の長さ、失敗なら -1 */
int rf_open(struct rf_session *s, uint8_t type, uint8_t st, const uint8_t *f, uint8_t *body,
            size_t max);

/* 通し番号を最初に戻す。keep_queue なら、受領を確認できていない分も含めて送り直す */
void rf_arq_reset(struct rf_arq *a, bool keep_queue);
size_t rf_arq_fill(struct rf_arq *a, uint8_t *seq, uint8_t *buf, int64_t now);
void rf_arq_acked(struct rf_arq *a, uint8_t ack);
bool rf_arq_accept(struct rf_arq *a, uint8_t seq);

/* ペアリングの共有秘密から、鍵を包むための一時鍵を作る */
void rf_pair_kek(const uint8_t secret[32], const uint8_t pub_ptx[RF_PUB_LEN],
                 const uint8_t pub_prx[RF_PUB_LEN], uint8_t kek[RF_KEY_LEN]);
