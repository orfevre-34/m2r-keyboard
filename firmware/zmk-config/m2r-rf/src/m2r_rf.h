/* 左右共通: モードの保存と切り替え、起動時のキー、無線の実行。設計は firmware/zmk-config/RF.md。 */
#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <zephyr/sys/util.h>

#include "rf_ptx.h"

/* ---------- モード(m2r_rf.c) ---------- */

#define M2R_RF_HAVE_KEY 0x01
#define M2R_RF_PAIRED 0x02   /* ドングルに鍵を渡し終えた(右だけが使う) */
#define M2R_RF_PAIR_REQ 0x04 /* 次の起動時に、ドングルと組にし直す(右だけが使う) */
#define M2R_RF_TRIAL BIT(3) /* 切り替えた直後。1 度もつながらなければ BLE に戻る */
/* ドングルの番号ごとの、鍵を渡し終えた印。0 番は M2R_RF_PAIRED、1〜4 番はビット 4〜7。左は右から
 * 知らされた 1〜4 番だけを持ち、右を探すときに使う */
#define M2R_RF_SLOTS_MASK 0xF0
#define M2R_RF_SLOT_FLAG(slot) ((slot) ? BIT(3 + (slot)) : M2R_RF_PAIRED)
BUILD_ASSERT(RF_SLOTS == 5);

/* ビヘイビアの引数。キーに置くのは M2R_RF_SELECT まで。残りは M2R Console が送る(layer_gatt.c) */
enum {
    M2R_RF_TOGGLE = 0,  /* BLE / 2.4GHz */
    M2R_RF_REPAIR = 1,  /* いまの番号のドングルと組にし直す */
    M2R_RF_SELECT = 2,  /* +0〜4: その番号のドングルで 2.4GHz にする。未登録ならペアリングを始める */
    M2R_RF_ADD = 10,    /* +0〜4: 登録済みでも、その番号でペアリングをやり直す */
    M2R_RF_REMOVE = 20, /* +0〜4: 登録を消す。使用中の番号は消さない */
};

struct m2r_rf_cfg {
    uint8_t version;
    uint8_t rf; /* 1 なら次の起動から 2.4GHz */
    uint8_t flags;
    uint8_t slot; /* 使うドングルの番号。以前は予約(常に 0) */
    uint8_t net_key[RF_KEY_LEN];
};
extern struct m2r_rf_cfg m2r_rf_cfg;

/* この起動が 2.4GHz モードか。起動中は変わらない */
bool m2r_rf_active(void);
int m2r_rf_save(void);
/* いま使っているドングルの番号。登録中や、左が右を探している間は、保存した番号と違う */
uint8_t m2r_rf_slot(void);
/* 番号を変えて、そのドングルにつなぎ直す。保存はしない */
void m2r_rf_use_slot(uint8_t slot);
void m2r_rf_current_key(uint8_t key[RF_KEY_LEN]);
/* 登録の一覧(M2R Console 用): [登録済み(ビット 0〜4), 使う番号, 番号ごとの rf_key_id(LE)] */
#define M2R_RF_SLOTS_INFO_LEN (2 + 2 * RF_SLOTS)
void m2r_rf_slots_info(uint8_t out[M2R_RF_SLOTS_INFO_LEN]);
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
/* m2r_rf_current_key のドングルへ移る。ペアリング中なら中止する */
void m2r_rf_link_switch(void);
/* 送信待ちがないか、つながっていない */
bool m2r_rf_link_idle(void);
bool m2r_rf_link_up(void);
/* もう片方もドングルとつながっているか */
bool m2r_rf_link_peer(void);
void m2r_rf_link_push(uint8_t type, const void *data, uint8_t len);
bool m2r_rf_link_acked(void); /* 受け取ったレコードの受領が、ドングルに届いたか */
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
void m2r_rf_link_pair_cancel(void); /* 鍵の計算が終わっていなければ、ペアリングを始めない */
#endif
