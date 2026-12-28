/* 左右共通: モードの保存と切り替え、起動時のキー、無線の実行。設計は firmware/zmk-config/RF.md。 */
#pragma once

#include <stdbool.h>
#include <stdint.h>

#include "rf_ptx.h"

/* ---------- モード(m2r_rf.c) ---------- */

#define M2R_RF_HAVE_KEY 0x01
#define M2R_RF_PAIRED 0x02   /* ドングルに鍵を渡し終えた(右だけが使う) */
#define M2R_RF_PAIR_REQ 0x04 /* 次の起動時に、ドングルと組にし直す(右だけが使う) */
#define M2R_RF_TRIAL BIT(3) /* 切り替えた直後。1 度もつながらなければ BLE に戻る */

struct m2r_rf_cfg {
    uint8_t version;
    uint8_t rf; /* 1 なら次の起動から 2.4GHz */
    uint8_t flags;
    uint8_t reserved;
    uint8_t net_key[RF_KEY_LEN];
};
extern struct m2r_rf_cfg m2r_rf_cfg;

/* この起動が 2.4GHz モードか。起動中は変わらない */
bool m2r_rf_active(void);
int m2r_rf_save(void);
void m2r_rf_trial_passed(void); /* 初めてつながったときに呼ぶ */
/* 保存してから、delay_ms 後に再起動する。保存できなければ再起動しない */
int m2r_rf_save_and_reboot(const struct m2r_rf_cfg *cfg, uint32_t delay_ms);
void m2r_rf_reboot_in(uint32_t delay_ms);
bool m2r_rf_rebooting(void);
/* 次の起動を BLE にして再起動する。設定を保存できなくても BLE で起動する */
void m2r_rf_go_ble(uint32_t delay_ms);
/* 再起動して、保存済みとは逆のモードを 1 回だけ試す。設定は書き換えない(左が右を探すときに使う) */
void m2r_rf_probe_other(void);
/* この起動が、逆のモードを試しているところか */
bool m2r_rf_probing(void);

/* ビヘイビアの本体。右はキー操作、左は右からの鍵の受け渡し */
int m2r_rf_on_behavior(uint32_t param1, uint32_t param2, uint32_t position);

/* ---------- 無線の実行(m2r_rf_link.c) ---------- */

enum m2r_rf_event_type { M2R_RF_EV_LINK, M2R_RF_EV_USB, M2R_RF_EV_RECORD, M2R_RF_EV_PAIRED };

struct m2r_rf_event {
    uint8_t type;
    bool on; /* LINK、USB */
    struct rf_rec rec;
};

/* 左右がそれぞれ実装する。システムワークキューから呼ばれる */
void m2r_rf_on_event(const struct m2r_rf_event *ev);
/* イベントの受け取りが追いつかなかった。いまの状態を取り直す */
void m2r_rf_on_overflow(void);

void m2r_rf_link_init(uint8_t station);
void m2r_rf_link_start(void);
void m2r_rf_link_stop(void);
bool m2r_rf_link_up(void);
/* もう片方もドングルとつながっているか */
bool m2r_rf_link_peer(void);
void m2r_rf_link_push(uint8_t type, const void *data, uint8_t len);
void m2r_rf_link_held(bool held);
void m2r_rf_link_activity(void);
/* ファームウェア更新のレコードを、更新用のスレッドへ渡す(m2r_rf_ota.c)。割り込みから呼ぶ */
void m2r_rf_ota_receive(const struct rf_rec *r);
#if defined(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
/* 最後に受け取った左のキーの状態、左の接続、ドングルの USB の状態 */
void m2r_rf_link_latest(uint8_t *keys, size_t len, bool *left, bool *usb);
/* 最後に受け取った PC の OS の推定。受け取っていなければ epoch が 0 */
struct rf_host m2r_rf_link_host(void);
/* 新しい鍵の対を作ってペアリングを始める。resume なら 20 秒で諦めて元の接続に戻る */
void m2r_rf_link_pair(bool resume);
#endif
