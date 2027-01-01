/*
 * M2R 動的ロータリーエンコーダー制御モジュール（Alt 保持型ウィンドウスイッチャー + BLE ライブ制御）。
 */

#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "m2r_trackball.h"
#include "m2r_layout.h"

#define M2R_ENC_PROTOCOL_VERSION 1
#define M2R_ENC_MAX_LAYERS 16
#define M2R_ENC_HEADER_SIZE 8
#define M2R_ENC_LAYER_ENTRY_SIZE 10
/* 末尾にトラックボールの追加ペイロード (感度 + 精密モード = M2R_TB_READ_TOTAL_SIZE バイト) が付くことがあります */
#define M2R_DIAG_KEYS 43
#define M2R_DIAG_SIZE (2 + 12 + 6 + M2R_DIAG_KEYS * 4)
#define M2R_ENC_READ_BUF_MAX \
    (M2R_ENC_HEADER_SIZE + M2R_ENC_MAX_LAYERS * M2R_ENC_LAYER_ENTRY_SIZE + M2R_TB_READ_TOTAL_SIZE + 4 + M2R_DIAG_SIZE + 1 + M2R_ASSIGN_SIZE)

/* エンコーダー動作モード (BLE GATT プロトコルと共通) */
enum m2r_enc_mode {
    M2R_ENC_MODE_KEYMAP = 0,      /* m2r.keymap の既定動作を使用 */
    M2R_ENC_MODE_SCROLL = 1,      /* 通常スクロール */
    M2R_ENC_MODE_SCROLL_FAST = 2, /* 高速スクロール */
    M2R_ENC_MODE_WIN_SWITCH = 3,  /* Alt 保持型ウィンドウスイッチャー */
    M2R_ENC_MODE_TAB_SWITCH = 4,  /* タブ切替 (Ctrl+Tab / Ctrl+Shift+Tab) */
    M2R_ENC_MODE_DESK_SWITCH = 5, /* 仮想デスクトップ切替 (Win+Ctrl+→/←) */
    M2R_ENC_MODE_VOLUME = 6,      /* 音量 上下 */
    M2R_ENC_MODE_ARROW_UD = 7,    /* 矢印 ↑/↓ */
    M2R_ENC_MODE_ARROW_LR = 8,    /* 矢印 ←/→ */
    M2R_ENC_MODE_PAGE = 9,        /* ページ送り PgUp/PgDn */
    M2R_ENC_MODE_ZOOM = 10,       /* ズーム Ctrl++ / Ctrl+- */
    M2R_ENC_MODE_UNDO_REDO = 11,  /* 元に戻す/やり直し Ctrl+Z / Ctrl+Y */
    M2R_ENC_MODE_NONE = 12,       /* 無効 */
    M2R_ENC_MODE_CUSTOM_KP = 13,  /* 任意 CW / CCW キーコード */
    M2R_ENC_MODE_MAX = 13,
};

#define M2R_ENC_FLAG_INVERT 0x01

/* BLE GATT Write サブコマンド (Char 7d2e0004) */
#define M2R_ENC_CMD_SET_LAYER 0x01
#define M2R_ENC_CMD_SET_SPEEDS 0x02
#define M2R_ENC_CMD_SAVE 0x03
#define M2R_ENC_CMD_RESET 0x04
/* 0x05: オートマウス, 0x06〜0x0A: トラックボール感度・精密モード・動き出しの速さ (m2r_trackball.h) */

/* 現在の全エンコーダー設定をバイナリへシリアライズし、書き込みバイト数を返す */
size_t m2r_encoder_serialize_state(uint8_t *buf, size_t max_len);

/* BLE GATT Write ペイロードを検証し、適用する（0=成功、負値=エラー） */
int m2r_encoder_handle_write(const uint8_t *data, size_t len);
