/*
 * M2R トラックボール感度 (カーソル CPI・スクロール倍率) の BLE ライブ制御モジュール。
 *
 * BLE GATT の 7d2e0004 (エンコーダー設定) に相乗りします。
 *   Read: エンコーダー設定の直後に 12 バイトを追加します (DT のノードがない構成では追加しません)。
 *     [0]=0xB1 (識別) [1]=flags (bit0=未保存, bit1=既定値を上書き中)
 *     [2..3]=センサー CPI (LE) [4..5]=実効 X CPI (LE) [6..7]=実効 Y CPI (LE)
 *     [8]=スクロール mul [9]=スクロール div [10..11]=0
 *   Write 0x06: [0x06, x u16 LE, y u16 LE, mul, div] (7 bytes) RAM のみ反映
 *   Write 0x07: 現在値を NVS ("m2r/tb" と "m2r/tbp") へ保存 (1 byte)
 *   Write 0x08: 上書きを消して DT の既定値へ戻し、NVS から削除 (1 byte)
 *
 * 精密モード (指定レイヤーのどれかが有効な間だけカーソル速度を下げる):
 *   Read: 0xB1 ブロックの直後に 8 バイトを追加します。
 *     [0]=0xB2 (識別) [1]=倍率 (パーセント 10〜100) [2..5]=レイヤーのビットマスク (u32 LE) [6..7]=0
 *     ビットマスクの bit n はレイヤー id n (zmk_keymap_layer_active の引数と同じ。index ではない)。
 *   Write 0x09: [0x09, percent, mask u32 LE] (6 bytes) RAM のみ反映。mask の bit0 は指定できません。
 *
 * 動き出しの速さ (PMW3610 の待機中の確認間隔の上限。0xB2 ブロックに同居):
 *   Read: 0xB2 ブロックの [6] = 符号 (0=500 ms 省電力・ビルド時の値, 1=100, 2=40, 3=20)
 *   Write 0x0A: [0x0A, 符号] (2 bytes) RAM のみ反映し、センサーへはワークキューから書き込む。範囲外は -EDOM。
 *   0x07 (保存) と 0x08 (リセット) は精密モードと同じ NVS キー ("m2r/tbp") を使います。
 */

#pragma once

#include <stddef.h>
#include <stdint.h>

#define M2R_TB_READ_ID 0xB1
#define M2R_TB_READ_SIZE 12

/* 精密モードのブロック (0xB1 ブロックの直後) */
#define M2R_TB_PREC_READ_ID 0xB2
#define M2R_TB_PREC_READ_SIZE 8
/* 追加ペイロード全体 (0xB1 ブロック + 0xB2 ブロック) */
#define M2R_TB_READ_TOTAL_SIZE (M2R_TB_READ_SIZE + M2R_TB_PREC_READ_SIZE)

#define M2R_TB_FLAG_DIRTY 0x01
#define M2R_TB_FLAG_OVERRIDDEN 0x02

/* BLE GATT Write サブコマンド (Char 7d2e0004) */
#define M2R_TB_CMD_SET 0x06
#define M2R_TB_CMD_SAVE 0x07
#define M2R_TB_CMD_RESET 0x08
#define M2R_TB_CMD_SET_PRECISION 0x09
#define M2R_TB_CMD_SET_IDLE 0x0A

#define M2R_TB_CPI_MIN 200
#define M2R_TB_CPI_MAX 3200
#define M2R_TB_SCROLL_MUL_MIN 1
#define M2R_TB_SCROLL_MUL_MAX 16
#define M2R_TB_SCROLL_DIV_MIN 1
#define M2R_TB_SCROLL_DIV_MAX 64

#define M2R_TB_PREC_PERCENT_MIN 10
#define M2R_TB_PREC_PERCENT_MAX 100
#define M2R_TB_PREC_PERCENT_DEFAULT 50

/* 動き出しの速さ: 待機中 (REST1〜3) のセンサー確認間隔の上限。符号 0〜3 = 500 / 100 / 40 / 20 ms */
#define M2R_TB_IDLE_CODE_MAX 3

/* 追加ペイロード (0xB1 と 0xB2 のブロック) を buf へ書き、バイト数を返す。DT のノードがない構成では 0 を返す */
size_t m2r_trackball_serialize(uint8_t *buf, size_t max_len);

/* 0x06〜0x09 の Write を検証して適用する (0=成功、-EINVAL=長さ違い、-EDOM=範囲外、-ENOTSUP=未対応) */
int m2r_trackball_handle_write(const uint8_t *data, size_t len);
