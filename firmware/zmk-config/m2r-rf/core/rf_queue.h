/*
 * 送信待ちレコードのキュー。先頭 inflight 件は送信済みで受領待ちなので、内容を変えない。
 * キーは「押下中の状態全体」を積むので、途中の 1 件が失われても最後の状態で必ず追いつく。
 * マウス移動とエンコーダーは差分なので、末尾へ合算して捨てない。
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define RF_REC_MAX 28
#define RF_REC_HDR 4 /* type, len, age(2) */
#define RF_BATCH_MAX 40
#define RF_QUEUE_LEN 24
#define RF_AGE_UNIT_US 50

enum rf_rec_type {
    RF_REC_KEYS = 1,  /* 左 → 右: 左の押下中キーのビットマップ */
    RF_REC_SENSOR,    /* 左 → 右: struct rf_sensor(差分) */
    RF_REC_BATTERY,   /* 左 → 右、右 → ドングル: 残量 1 バイト */
    RF_REC_KBD,       /* 右 → PC: HID キーボードレポート本体 */
    RF_REC_CONSUMER,  /* 右 → PC: HID コンシューマーレポート本体 */
    RF_REC_MOUSE,     /* 右 → PC: struct rf_mouse(移動は差分) */
    RF_REC_CMD,       /* 右 → 左: 左右間コマンド */
    RF_REC_MODE_BLE,  /* 右 → 左: BLE へ戻る指示。左 → 右では受領の通知 */
    RF_REC_LEFT_LINK, /* ドングル → 右: 左の接続状態 1 バイト */
    RF_REC_STAT,      /* 右 → ドングル: 左の区間の遅延の統計 */
    RF_REC_LIVE,  /* Console request/reply */
    RF_REC_LAYER, /* active layer and capabilities */
    RF_REC_HOST,  /* ドングル → 右: struct rf_host(PC の OS の推定) */
    RF_REC_OTA,   /* ドングル → 左右: ファームウェアの更新(rf_ota.h) */
    RF_REC_OTA_STATE, /* 左右 → ドングル: 更新の状態 */
};

struct rf_mouse {
    uint8_t buttons;
    int16_t d[4]; /* x, y, 縦スクロール, 横スクロール */
} __attribute__((packed));

struct rf_sensor {
    uint8_t index;
    uint8_t channel;
    int32_t v[2]; /* 整数部、100 万分の 1 単位の小数部 */
} __attribute__((packed));

struct rf_host {
    uint16_t epoch; /* USB の列挙の番号。変わったら、PC が変わったかもしれない */
    uint8_t os;     /* rf_host.h の RF_OS_*。まだ決まっていなければ 0 */
} __attribute__((packed));

struct rf_rec {
    uint8_t type;
    uint8_t len;
    uint16_t age; /* 積む前にかかった時間 */
    int64_t t;    /* 積んだ時刻(us) */
    uint8_t data[RF_REC_MAX];
};

struct rf_queue {
    struct rf_rec r[RF_QUEUE_LEN];
    uint8_t head, count, inflight;
    uint32_t dropped;
};

void rf_queue_reset(struct rf_queue *q);
/* 満杯なら受領待ちでない最古のレコードを捨てて積む(差分は合算して残す) */
void rf_queue_push(struct rf_queue *q, uint8_t type, const void *data, uint8_t len, int64_t now,
                   uint16_t age);
struct rf_rec *rf_queue_at(struct rf_queue *q, uint8_t i);
void rf_queue_pop(struct rf_queue *q, uint8_t n);
/* 受領待ちの件数を決めて buf へ書き出し、バイト数を返す。再送時は同じ件数を使う */
size_t rf_queue_encode(struct rf_queue *q, uint8_t *buf, size_t max, int64_t now);
/* 書き出し済みレコードを 1 件読む。終端なら 0、不正なら -1、それ以外は消費したバイト数 */
int rf_rec_decode(const uint8_t *buf, size_t len, struct rf_rec *out);
