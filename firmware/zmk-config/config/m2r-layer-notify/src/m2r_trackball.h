/*
 * M2R トラックボール感度 (カーソル CPI・スクロール倍率) の BLE ライブ制御モジュール。
 *
 * BLE GATT の 7d2e0004 (エンコーダー設定) に相乗りします。
 *   Read: エンコーダー設定の直後に 12 バイトを追加します (DT のノードがない構成では追加しません)。
 *     [0]=0xB1 (識別) [1]=flags (bit0=未保存, bit1=既定値を上書き中)
 *     [2..3]=センサー CPI (LE) [4..5]=実効 X CPI (LE) [6..7]=実効 Y CPI (LE)
 *     [8]=スクロール mul [9]=スクロール div [10..11]=0
 *   Write 0x06: [0x06, x u16 LE, y u16 LE, mul, div] (7 bytes) RAM のみ反映
 *   Write 0x07: 現在値を NVS ("m2r/tb") へ保存 (1 byte)
 *   Write 0x08: 上書きを消して DT の既定値へ戻し、NVS から削除 (1 byte)
 */

#pragma once

#include <stddef.h>
#include <stdint.h>

#define M2R_TB_READ_ID 0xB1
#define M2R_TB_READ_SIZE 12

#define M2R_TB_FLAG_DIRTY 0x01
#define M2R_TB_FLAG_OVERRIDDEN 0x02

/* BLE GATT Write サブコマンド (Char 7d2e0004) */
#define M2R_TB_CMD_SET 0x06
#define M2R_TB_CMD_SAVE 0x07
#define M2R_TB_CMD_RESET 0x08

#define M2R_TB_CPI_MIN 200
#define M2R_TB_CPI_MAX 3200
#define M2R_TB_SCROLL_MUL_MIN 1
#define M2R_TB_SCROLL_MUL_MAX 16
#define M2R_TB_SCROLL_DIV_MIN 1
#define M2R_TB_SCROLL_DIV_MAX 64

/* 追加ペイロードを buf へ書き、バイト数を返す。DT のノードがない構成では 0 を返す */
size_t m2r_trackball_serialize(uint8_t *buf, size_t max_len);

/* 0x06〜0x08 の Write を検証して適用する (0=成功、-EINVAL=長さ違い、-EDOM=範囲外、-ENOTSUP=未対応) */
int m2r_trackball_handle_write(const uint8_t *data, size_t len);
