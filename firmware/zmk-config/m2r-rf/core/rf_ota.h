/*
 * 2.4GHz 経由のファームウェア更新の受信側。フラッシュの操作は rf_ota_io を通すので、ホストでも試せる。
 *
 *   アプリ領域(0x27000〜0xec000)を半分に分け、動作中のアプリは前半、受信した内容は後半に置く。
 *     前半 0x27000〜0x89000   動作中のアプリ
 *     後半 0x89000〜0xeb000   受信用
 *   SoftDevice、storage、ブートローダーの領域は、ここからは一切書き換えない。
 *
 *   Console → ドングル → 左右(RF_REC_OTA): [操作 1][更新の番号 1][内容]
 *   左右 → ドングル → Console(RF_REC_OTA_STATE): struct rf_ota_state または struct rf_ota_digest
 *
 * データは先頭から順にだけ受け付ける。抜けや重複は読み飛ばし、次に必要な位置を知らせる。Console は
 * その位置から送り直すので、無線が途切れても続きから再開できる。
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define RF_OTA_PROTO 1
#define RF_OTA_PAGE 0x1000u
#define RF_OTA_APP 0x27000u
#define RF_OTA_SLOT 0x62000u
#define RF_OTA_STAGE (RF_OTA_APP + RF_OTA_SLOT)
#define RF_OTA_RAM_START 0x20000000u
#define RF_OTA_RAM_END 0x20040000u
#define RF_OTA_CHUNK 24 /* 1 回に送る量。4 の倍数にする */
#define RF_OTA_REPORT_EVERY 8

enum rf_ota_op {
    RF_OTA_POLL = 1, /* 内容なし。いまの状態を返す */
    RF_OTA_BEGIN,    /* [左右 1][予約 1][大きさ 4][SHA-256 の前半 16] */
    RF_OTA_BEGIN2,   /* [SHA-256 の後半 16]。同じ内容なら、続きから再開する */
    RF_OTA_DATA,     /* [何番目か 2][データ 24]。最後だけ短くてよい(4 の倍数) */
    RF_OTA_SWAP,     /* 検証を終えた内容に入れ替えて再起動する */
    RF_OTA_ABORT,
    RF_OTA_DIGEST, /* [大きさ 4]。動作中のアプリの SHA-256 を返す */
};

enum rf_ota_phase {
    RF_OTA_IDLE,
    RF_OTA_ERASING,
    RF_OTA_RECEIVING,
    RF_OTA_VERIFYING,
    RF_OTA_READY,
    RF_OTA_SWAPPING,
    RF_OTA_FAILED,
};

enum rf_ota_err {
    RF_OTA_OK,
    RF_OTA_E_SIDE,    /* 左右が違う */
    RF_OTA_E_SIZE,    /* 大きすぎる、または不正 */
    RF_OTA_E_IMAGE,   /* 先頭のベクターが、このアドレスで動くアプリではない */
    RF_OTA_E_TAG,     /* 2.4GHz の更新に対応したファームウェアではない */
    RF_OTA_E_HASH,    /* SHA-256 が合わない */
    RF_OTA_E_FLASH,   /* 消去または書き込みの失敗 */
    RF_OTA_E_BATTERY, /* 電池の残量が少ない */
    RF_OTA_E_BOOT,    /* ブートローダーの設定が想定と違う、または CRC の照合を外せない */
    RF_OTA_E_SELF,    /* 動作中のアプリが前半に収まっていない */
};

struct rf_ota_state {
    uint8_t kind; /* 1 */
    uint8_t proto, session, phase, err, side, battery;
    uint8_t blocked; /* この機器では入れ替えられない理由(enum rf_ota_err)。0 なら入れ替えられる */
    uint32_t size;
    uint16_t next;  /* 次に受け取るデータの番号 */
    uint16_t work;  /* 消去・検証を終えたページ数 */
    uint32_t up_ms; /* 起動からの時間。再起動したことを Console が確かめる */
} __attribute__((packed));

struct rf_ota_digest {
    uint8_t kind; /* 2 */
    uint8_t session;
    uint32_t size;
    uint8_t sha[16]; /* SHA-256 の前半 */
} __attribute__((packed));

/* ファームウェアに埋め込む判別用の情報。Console も UF2 の中から探す */
struct rf_ota_tag {
    uint8_t magic[16];
    uint8_t proto, side;
    uint8_t reserved[2];
    uint32_t base; /* 動作するアドレス */
} __attribute__((packed));
#define RF_OTA_TAG_MAGIC {'M', '2', 'R', '-', 'O', 'T', 'A', '-', 'T', 'A', 'G', 0x9d, 0x31, 0xc7, 0x5e, 0xa2}

struct rf_sha256 {
    uint32_t h[8];
    uint32_t len;
    uint8_t buf[64];
};
void rf_sha256_init(struct rf_sha256 *s);
void rf_sha256_update(struct rf_sha256 *s, const uint8_t *p, size_t n);
void rf_sha256_final(struct rf_sha256 *s, uint8_t out[32]);

struct rf_ota_io {
    bool (*erase)(void *ctx, uint32_t addr); /* 1 ページ */
    bool (*write)(void *ctx, uint32_t addr, const uint8_t *data, size_t len);
    const uint8_t *(*map)(void *ctx, uint32_t addr); /* 読み出し用のアドレス */
    void (*send)(void *ctx, const void *data, uint8_t len);
    uint8_t (*battery)(void *ctx);   /* 残量(%)。給電中は 100 */
    enum rf_ota_err (*blocked)(void *ctx); /* 入れ替えられない理由。なければ RF_OTA_OK */
    uint32_t (*uptime_ms)(void *ctx);
    bool (*unlock)(void *ctx); /* 入れ替えの直前に、ブートローダーの CRC の照合を外す */
};
#define RF_OTA_MIN_BATTERY 20

struct rf_ota {
    const struct rf_ota_io *io;
    void *ctx;
    struct rf_sha256 sha;
    uint8_t want[32], pending[16];
    uint32_t size, pending_size, run_size, run_done;
    uint16_t next, work;
    uint8_t side, session, phase, err, pending_side, pending_session;
    bool pending_ok, gap_told;
};

void rf_ota_init(struct rf_ota *o, uint8_t side, const struct rf_ota_io *io, void *ctx);
void rf_ota_record(struct rf_ota *o, const uint8_t *d, size_t len);
/* 消去と検証を 1 ページ分進める。続きがあれば true */
bool rf_ota_step(struct rf_ota *o);
/* 先頭のベクターと判別用の情報を確かめる。RF_OTA_OK なら書き込んでよい */
enum rf_ota_err rf_ota_check_image(const uint8_t *image, uint32_t size, uint8_t side);

/* ブートローダー 0.9.2 の設定ページ(0xff000)の先頭 8 バイトから判断する。bank_0 が有効(1)で
 * なければ、入れ替えた後に無効と判定される */
bool rf_ota_boot_settings_ok(const uint8_t settings[8]);
/* bank_0_crc が 0(照合しない)なら false。シリアル DFU や OTA で書いた機体では true になり、word に、
 * 先頭のワードへ書く値を入れる。1 のビットを 0 にするだけなので、ページを消さずに書ける。
 * 途中で電源が切れても、bank_0 は有効のまま残る */
bool rf_ota_boot_crc_clear(const uint8_t settings[8], uint32_t *word);
