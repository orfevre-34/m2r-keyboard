/*
 * ドングルを挿した PC の OS。
 *   ドングル側: USB 列挙で PC が送る「文字列記述子の GET_DESCRIPTOR」の wLength の並びから推定する
 *   右手側:     手動設定、M2R Console からの通知、ドングルの推定、前回の判定から 1 つに決める
 * USB にも ZMK にも依存しない。値は m2r_host_os.h のスロット値と同じ。
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum { RF_OS_UNKNOWN = 0, RF_OS_WINDOWS = 1, RF_OS_MACOS = 2 };

/* ---------- ドングル側 ---------- */

#define RF_HOST_LOG 18           /* 記録する要求の数。診断用のレポート(44 バイト)に収まる数 */
#define RF_HOST_QUIET_US 500000  /* 要求がこの時間途切れたら、並びがそろったとみなす */

struct rf_host_probe {
    uint16_t epoch;  /* USB の列挙の番号。0 は使わない */
    uint16_t len[RF_HOST_LOG];
    uint8_t count;   /* 届いた要求の数(記録しきれなかった分も含む) */
    uint8_t judged;  /* 最後に判定したときの count */
    uint8_t os;
    int64_t last;    /* 最後の要求の時刻(us) */
};

/* wLength の並びから OS を推定する。確信が持てなければ RF_OS_UNKNOWN */
uint8_t rf_host_guess(const uint16_t *len, size_t n);
/* USB リセット。新しい列挙として記録をやり直す */
void rf_host_reset(struct rf_host_probe *p);
void rf_host_request(struct rf_host_probe *p, uint16_t wlength, int64_t now);
/* 定期的に呼ぶ。OS が決まったときに 1 度だけ true を返す。決まった値は次のリセットまで変えない */
bool rf_host_poll(struct rf_host_probe *p, bool configured, int64_t now);

/* ---------- 右手側 ---------- */

struct rf_host_os {
    uint16_t epoch;   /* ドングルが最後に知らせた列挙の番号。0 は未受信(古いドングルを含む) */
    uint8_t manual;   /* 手動設定。RF_OS_UNKNOWN なら自動 */
    uint8_t last;     /* 自動で最後に判定できた OS。手動設定の値は入れない */
    uint8_t notified; /* いまの列挙で Console が知らせた OS */
    uint8_t guess;    /* いまの列挙のドングルの推定 */
};

/* いま使う OS。RF_OS_UNKNOWN なら、まだ一度も判定できていない */
uint8_t rf_host_os_value(const struct rf_host_os *h);
/* 以下は、last が変わった(保存が必要な)とき true を返す */
bool rf_host_os_notify(struct rf_host_os *h, uint8_t os);
bool rf_host_os_report(struct rf_host_os *h, uint16_t epoch, uint8_t os);
