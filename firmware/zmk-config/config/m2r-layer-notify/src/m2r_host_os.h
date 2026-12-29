/*
 * M2R ホスト OS (Windows / macOS) プロファイル管理モジュール。
 *
 * BT プロファイル (0..N-1) および USB 接続ごとにホスト OS 設定を NVS へ永続保存し、
 * 接続先の切替に連動してロータリーエンコーダー・ボールジェスチャー・スクロール方向を切り替える。
 * 2.4GHz ドングルの接続中は BT スロットの設定を使わず、ドングル用の設定と判定結果から決める。
 */

#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define M2R_HOST_OS_PROTOCOL_VERSION 1
#define M2R_HOST_OS_MAX_PROFILES 8
#define M2R_HOST_OS_HEADER_SIZE 5
/* 2.4GHz 対応の構成だけが、BT スロットの後ろに付ける */
#define M2R_HOST_OS_DONGLE_SIZE 17 /* OS の 5 バイトと m2r_rf_slots_info の 12 バイト */
#define M2R_HOST_OS_READ_BUF_MAX                                                                   \
    (M2R_HOST_OS_HEADER_SIZE + M2R_HOST_OS_MAX_PROFILES + M2R_HOST_OS_DONGLE_SIZE)

/* スロット記憶値 (0=未設定/自動、既定Windows, 1=Windows確定, 2=macOS確定) */
enum m2r_host_os_slot_val {
    M2R_HOST_OS_SLOT_AUTO = 0,
    M2R_HOST_OS_SLOT_WINDOWS = 1,
    M2R_HOST_OS_SLOT_MACOS = 2,
    M2R_HOST_OS_SLOT_MAX = 2,
};

/* 実効アクティブ OS */
enum m2r_host_os_active {
    M2R_HOST_OS_ACTIVE_WINDOWS = 0,
    M2R_HOST_OS_ACTIVE_MACOS = 1,
};

/* オプションフラグ */
#define M2R_HOST_OS_FLAG_MAC_INVERT_SCROLL 0x01

/* BLE GATT Write サブコマンド (Char 7d2e0005) */
#define M2R_HOST_OS_CMD_SET_BT_SLOT 0x01 /* [0x01, slot, os_val] */
#define M2R_HOST_OS_CMD_SET_USB 0x02     /* [0x02, os_val] */
#define M2R_HOST_OS_CMD_SET_ACTIVE 0x03  /* [0x03, os_val] */
#define M2R_HOST_OS_CMD_SET_FLAGS 0x04   /* [0x04, flags] */
/* 以下は 2.4GHz 対応の構成だけ */
#define M2R_HOST_OS_CMD_SET_DONGLE 0x05    /* [0x05, os_val] ドングル用の手動設定(0=自動) */
#define M2R_HOST_OS_CMD_NOTIFY_DONGLE 0x06 /* [0x06, os_val] ドングルを挿した PC の OS */

/* 現在アクティブな接続先のホスト OS を返す (0=Windows, 1=macOS) */
uint8_t m2r_host_os_current(void);

/* 現在アクティブな接続先が macOS かどうかを返す */
bool m2r_host_os_is_macos(void);

/* 現在 macOS かつ macOS スクロール反転オプションが有効かどうかを返す */
bool m2r_host_os_mac_invert_scroll(void);

/* BT ペアリング削除時に対象スロットの OS 記憶を未設定 (Auto) へ戻す。
 * 2.4GHz の間はペアリングの削除が実行されないので、何もしない */
void m2r_host_os_reset_bt_slot(uint8_t slot);
void m2r_host_os_reset_all_bt_slots(void);

/* 現在のホスト OS 設定をバイナリへシリアライズする (5 + N bytes。2.4GHz 対応の構成では + 5) */
size_t m2r_host_os_serialize_state(uint8_t *buf, size_t max_len);

/* BLE GATT Write ペイロードを検証・適用し、NVS へ非同期保存する */
int m2r_host_os_handle_write(const uint8_t *data, size_t len);

/* ドングルが送ってきた、USB の列挙の番号と OS の推定 (0=不明) を反映する (m2r_rf_right.c が呼ぶ) */
void m2r_host_os_dongle_report(uint16_t epoch, uint8_t os);
/* 使うドングルを変えた。前のドングルの PC の通知と推定を捨て、移った先で最後に使った OS に戻す */
void m2r_host_os_dongle_switch(uint8_t from, uint8_t to);
