/* 右と左の間だけで使う形式 */
#pragma once

#include <stdint.h>

#define M2R_RF_KEYS_LEN 6 /* 48 キーまで。M2R は 43 キー */

struct m2r_rf_cmd {
    char behavior[9];
    uint32_t param1, param2;
    uint8_t position, source, state;
} __attribute__((packed));

/* BLE で鍵を渡す手順。ビヘイビアの position で区別する */
#define M2R_RF_STEP_KEY0 1
#define M2R_RF_STEP_KEY1 2
#define M2R_RF_STEP_COMMIT 3

static inline uint32_t m2r_rf_key_check(const uint32_t k[4]) {
    return k[0] ^ (k[1] * 3) ^ (k[2] * 5) ^ (k[3] * 7) ^ 0x4D325246;
}
