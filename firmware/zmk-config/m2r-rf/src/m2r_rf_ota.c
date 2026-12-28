/* 左右共通: 2.4GHz 経由のファームウェア更新の実行部。状態の管理は core/rf_ota.c、入れ替えは
 * m2r_rf_swap.c。無線の割り込みから受け取り、優先度の低いスレッドで処理するので、打鍵を優先する */
#include "m2r_rf.h"

#include <nrf.h>
#include <nrfx_nvmc.h>
#include <zephyr/drivers/flash.h>
#include <zephyr/kernel.h>
#include <zmk/battery.h>

#include "rf_ota.h"

#define SIDE (IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL) ? RF_RIGHT : RF_LEFT)
#define BOOT_SETTINGS 0xff000 /* ブートローダー 0.9.2 の設定ページ */

/* Console と受信側が、左右の取り違えと未対応のファームウェアを見つけるために読む。
 * volatile にして、値を埋め込んだ最適化で消えないようにする */
static const volatile struct rf_ota_tag tag __aligned(4) = {
    .magic = RF_OTA_TAG_MAGIC, .proto = RF_OTA_PROTO, .side = SIDE, .base = RF_OTA_APP};

BUILD_ASSERT(CONFIG_FLASH_LOAD_OFFSET == RF_OTA_APP);
BUILD_ASSERT(RF_OTA_STAGE + RF_OTA_SLOT <= CONFIG_FLASH_LOAD_OFFSET + CONFIG_FLASH_LOAD_SIZE,
             "受信用の領域が storage と重なる");
BUILD_ASSERT(sizeof(struct rf_ota_state) <= RF_REC_MAX && sizeof(struct rf_ota_digest) <= RF_REC_MAX);

extern char _flash_used[]; /* このアプリの大きさ(リンカーが決める) */

static const struct device *const flash = DEVICE_DT_GET(DT_CHOSEN(zephyr_flash_controller));

/* 他のスレッドがフラッシュを操作していない状態で、割り込みを止める */
static unsigned int lock_nvmc(void) {
    for (;;) {
        unsigned int key = irq_lock();

        if (NRF_NVMC->CONFIG == NVMC_CONFIG_WEN_Ren && NRF_NVMC->READY) {
            return key;
        }
        irq_unlock(key);
        k_sleep(K_MSEC(1));
    }
}

/* 消去中は CPU が止まる。1 ページを一度に消すと約 85ms 止まり、無線と打鍵に影響するので、
 * 3ms ずつに分けて間を空ける */
#define ERASE_SLICE_MS 3
#define ERASE_REST K_MSEC(3)

static bool blank(uint32_t addr) {
    for (const uint32_t *p = (const uint32_t *)addr; p < (const uint32_t *)(addr + RF_OTA_PAGE); p++) {
        if (*p != UINT32_MAX) {
            return false;
        }
    }
    return true;
}

static bool erase(void *ctx, uint32_t addr) {
    for (int i = 0; i < 3 && !blank(addr); i++) {
        bool done = false;

        nrfx_nvmc_page_partial_erase_init(addr, ERASE_SLICE_MS);
        while (!done) {
            unsigned int key = lock_nvmc();
            done = nrfx_nvmc_page_partial_erase_continue();
            irq_unlock(key);
            k_sleep(ERASE_REST);
        }
    }
    return blank(addr);
}

static bool write(void *ctx, uint32_t addr, const uint8_t *data, size_t len) {
    return flash_write(flash, addr, data, len) == 0;
}

static const uint8_t *map(void *ctx, uint32_t addr) { return (const uint8_t *)addr; }

static void send(void *ctx, const void *data, uint8_t len) {
    m2r_rf_link_push(RF_REC_OTA_STATE, data, len);
}

static uint8_t battery(void *ctx) {
    return NRF_POWER->USBREGSTATUS & POWER_USBREGSTATUS_VBUSDETECT_Msk
               ? 100
               : zmk_battery_state_of_charge();
}

static enum rf_ota_err blocked(void *ctx) {
    return (uint32_t)_flash_used > RF_OTA_SLOT                             ? RF_OTA_E_SELF
           : !rf_ota_boot_settings_ok((const uint8_t *)BOOT_SETTINGS) ? RF_OTA_E_BOOT
                                                                            : RF_OTA_OK;
}

static uint32_t uptime(void *ctx) { return k_uptime_get_32(); }

/* 照合を外した後も、動作中のアプリはそのまま起動できる */
static bool unlock(void *ctx) {
    const uint8_t *settings = (const uint8_t *)BOOT_SETTINGS;
    uint32_t word;

    return !rf_ota_boot_crc_clear(settings, &word) ||
           (flash_write(flash, BOOT_SETTINGS, &word, sizeof(word)) == 0 &&
            !rf_ota_boot_crc_clear(settings, &word) && rf_ota_boot_settings_ok(settings));
}

static const struct rf_ota_io io = {erase, write, map, send, battery, blocked, uptime, unlock};

K_MSGQ_DEFINE(ota_records, sizeof(struct rf_rec), 32, 8);

/* 無線の割り込みから呼ばれる。あふれた分は、Console が次に必要な位置を聞いて送り直す */
void m2r_rf_ota_receive(const struct rf_rec *r) { k_msgq_put(&ota_records, r, K_NO_WAIT); }

void m2r_rf_swap(uint32_t size);

static void ota_main(void) {
    static struct rf_ota ota;
    struct rf_rec r;
    bool more = false;

    rf_ota_init(&ota, tag.side, &io, NULL);
    for (;;) {
        if (k_msgq_get(&ota_records, &r, more ? K_NO_WAIT : K_FOREVER) == 0) {
            do {
                rf_ota_record(&ota, r.data, r.len);
            } while (k_msgq_get(&ota_records, &r, K_NO_WAIT) == 0);
        }
        if (ota.phase == RF_OTA_SWAPPING) {
            k_sleep(K_MSEC(300)); /* 始めることを Console へ知らせる */
            m2r_rf_link_stop();
            (void)lock_nvmc();
            __disable_irq();
            m2r_rf_swap(ota.size);
        }
        more = rf_ota_step(&ota);
    }
}
K_THREAD_DEFINE(m2r_ota_thread, 1536, ota_main, NULL, NULL, NULL, 10, 0, 0);
