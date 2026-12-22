#include "rf_crypto_port.h"

#include <nrf.h>
#include <string.h>
#include <zephyr/kernel.h>
#include <zephyr/random/random.h>

#include "rf_proto.h"

void rf_aes128(const uint8_t key[16], const uint8_t in[16], uint8_t out[16]) {
    static struct {
        uint8_t key[16], clear[16], cipher[16];
    } ecb __aligned(4);
    unsigned int lock = irq_lock(); /* 1 ブロック約 7us。割り込みとスレッドの両方から使う */

    memcpy(ecb.key, key, 16);
    memcpy(ecb.clear, in, 16);
    NRF_ECB->ECBDATAPTR = (uint32_t)&ecb;
    do { /* CCM / AAR と回路を共有しており、中断されることがある */
        NRF_ECB->EVENTS_ENDECB = 0;
        NRF_ECB->EVENTS_ERRORECB = 0;
        __DMB();
        NRF_ECB->TASKS_STARTECB = 1;
        while (!NRF_ECB->EVENTS_ENDECB && !NRF_ECB->EVENTS_ERRORECB) {
        }
    } while (!NRF_ECB->EVENTS_ENDECB);
    __DMB();
    memcpy(out, ecb.cipher, 16);
    irq_unlock(lock);
}

static uint8_t pool[64];
static uint8_t pool_len;

static void refill(struct k_work *work) {
    uint8_t fresh[sizeof(pool)];

    if (sys_csrand_get(fresh, sizeof(fresh))) {
        k_work_reschedule(k_work_delayable_from_work(work), K_MSEC(10));
        return;
    }
    unsigned int lock = irq_lock();
    memcpy(&pool[pool_len], fresh, sizeof(pool) - pool_len);
    pool_len = sizeof(pool);
    irq_unlock(lock);
}
static K_WORK_DELAYABLE_DEFINE(refill_work, refill);

bool rf_random(uint8_t *out, size_t len) {
    unsigned int lock = irq_lock();
    bool ok = pool_len >= len;

    if (ok) {
        pool_len -= len;
        memcpy(out, &pool[pool_len], len);
        memset(&pool[pool_len], 0, len);
    }
    irq_unlock(lock);
    if (!ok || pool_len < sizeof(pool) / 2) {
        k_work_schedule(&refill_work, K_NO_WAIT);
    }
    return ok;
}

void rf_crypto_port_init(void) { k_work_schedule(&refill_work, K_NO_WAIT); }
