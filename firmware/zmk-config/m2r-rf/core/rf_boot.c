#include "rf_boot.h"

#include <string.h>

#define RESETPIN 0x1u
/* DOG、SREQ、LOCKUP、OFF、LPCOMP、DIF、NFC、VBUS。電源投入ではどのビットも立たない */
#define OTHERS 0x1f000eu

bool rf_boot_by_button(uint32_t resetreas) { return (resetreas & (RESETPIN | OTHERS)) == RESETPIN; }

void rf_boot_init(struct rf_boot *b, bool by_button, uint8_t key_ble, uint8_t key_rf) {
    memset(b, 0, sizeof(*b));
    b->key[RF_BOOT_BLE] = key_ble;
    b->key[RF_BOOT_RF] = key_rf;
    b->open = by_button;
}

bool rf_boot_key(struct rf_boot *b, uint32_t position, bool pressed, int64_t now_ms) {
    if (!b->open) {
        return false;
    }
    if (pressed && !b->mode && now_ms <= RF_BOOT_WINDOW_MS) {
        for (uint8_t m = RF_BOOT_BLE; m <= RF_BOOT_RF; m++) {
            if (position == b->key[m]) {
                b->mode = m;
                b->since = now_ms;
                return true;
            }
        }
    }
    /* 離した、ほかのキーも押されている、または起動後に押した。次のリセットまで受け付けない */
    b->open = false;
    return false;
}

enum rf_boot_mode rf_boot_result(struct rf_boot *b, int64_t now_ms) {
    if (!b->open || !b->mode || now_ms - b->since < RF_BOOT_HOLD_MS) {
        return RF_BOOT_NONE;
    }
    b->open = false;
    return (enum rf_boot_mode)b->mode;
}
