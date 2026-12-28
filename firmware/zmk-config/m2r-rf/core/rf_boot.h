/*
 * 起動時のキーによる接続方法の選択。
 * キーを 1 つ押したままリセットボタンを 1 回押し、約 1 秒押し続けると、そのキーの接続方法に切り替える。
 */
#pragma once

#include <stdbool.h>
#include <stdint.h>

/* 起動からこの時間までに押下が届いたキーを、起動時に押されていたとみなす */
#define RF_BOOT_WINDOW_MS 1500
#define RF_BOOT_HOLD_MS 1000

enum rf_boot_mode { RF_BOOT_NONE, RF_BOOT_BLE, RF_BOOT_RF };

struct rf_boot {
    uint8_t key[3]; /* [enum rf_boot_mode] キーの位置 */
    uint8_t mode;   /* 押し続けているキーの接続方法 */
    bool open;      /* まだ選べるか */
    int64_t since;
};

/* nRF52840 の RESETREAS の値から、リセットボタンでの起動かを判断する。前回の起動時に消去してあること */
bool rf_boot_by_button(uint32_t resetreas);

void rf_boot_init(struct rf_boot *b, bool by_button, uint8_t key_ble, uint8_t key_rf);
/* この片側のキーの変化を渡す。対象のキーを押し始めたら true(RF_BOOT_HOLD_MS 後に rf_boot_result を呼ぶ) */
bool rf_boot_key(struct rf_boot *b, uint32_t position, bool pressed, int64_t now_ms);
/* 決まった接続方法。1 度返したら、次からは RF_BOOT_NONE */
enum rf_boot_mode rf_boot_result(struct rf_boot *b, int64_t now_ms);
