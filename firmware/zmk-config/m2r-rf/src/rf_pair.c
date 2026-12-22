#include "rf_pair.h"

#include <psa/crypto.h>
#include <string.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>

LOG_MODULE_REGISTER(m2r_rf_pair, LOG_LEVEL_WRN);

enum { REQ_BEGIN, REQ_PEER };

static atomic_t requests;
static K_SEM_DEFINE(wake, 0, 1);
static void (*ready_cb)(const uint8_t *);
static void (*kek_cb)(const uint8_t *);
static uint8_t own_pub[RF_PUB_LEN], peer_pub[RF_PUB_LEN];
static bool peer_ptx;
static psa_key_id_t own_key;

static void begin(void) {
    psa_key_attributes_t a = PSA_KEY_ATTRIBUTES_INIT;
    uint8_t pub[1 + RF_PUB_LEN]; /* 非圧縮形式の先頭 0x04 を除いて送る */
    size_t len;

    if (own_key) {
        psa_destroy_key(own_key);
        own_key = 0;
    }
    psa_set_key_type(&a, PSA_KEY_TYPE_ECC_KEY_PAIR(PSA_ECC_FAMILY_SECP_R1));
    psa_set_key_bits(&a, 256);
    psa_set_key_usage_flags(&a, PSA_KEY_USAGE_DERIVE);
    psa_set_key_algorithm(&a, PSA_ALG_ECDH);
    if (psa_crypto_init() || psa_generate_key(&a, &own_key) ||
        psa_export_public_key(own_key, pub, sizeof(pub), &len) || len != sizeof(pub)) {
        LOG_ERR("鍵の対を作れません");
        return;
    }
    memcpy(own_pub, &pub[1], RF_PUB_LEN);
    ready_cb(own_pub);
}

static void finish(void) {
    uint8_t pub[1 + RF_PUB_LEN] = {0x04}, secret[32], kek[RF_KEY_LEN];
    size_t len;

    unsigned int lock = irq_lock();
    memcpy(&pub[1], peer_pub, RF_PUB_LEN);
    irq_unlock(lock);
    /* 曲線上にない点は PSA が拒否する */
    if (psa_raw_key_agreement(PSA_ALG_ECDH, own_key, pub, sizeof(pub), secret, sizeof(secret),
                              &len) ||
        len != sizeof(secret)) {
        LOG_ERR("鍵共有に失敗しました");
        return;
    }
    rf_pair_kek(secret, peer_ptx ? &pub[1] : own_pub, peer_ptx ? own_pub : &pub[1], kek);
    kek_cb(kek);
    memset(secret, 0, sizeof(secret));
    memset(kek, 0, sizeof(kek));
}

static void pair_thread(void *a, void *b, void *c) {
    for (;;) {
        k_sem_take(&wake, K_FOREVER);
        if (atomic_test_and_clear_bit(&requests, REQ_BEGIN)) {
            begin();
        }
        if (atomic_test_and_clear_bit(&requests, REQ_PEER)) {
            finish();
        }
    }
}
K_THREAD_DEFINE(m2r_rf_pair, 3072, pair_thread, NULL, NULL, NULL, K_LOWEST_APPLICATION_THREAD_PRIO,
                0, 0);

void rf_pair_begin(void (*ready)(const uint8_t *)) {
    ready_cb = ready;
    atomic_set_bit(&requests, REQ_BEGIN);
    k_sem_give(&wake);
}

void rf_pair_peer(const uint8_t peer[RF_PUB_LEN], bool peer_is_ptx, void (*kek)(const uint8_t *)) {
    unsigned int lock = irq_lock();
    memcpy(peer_pub, peer, RF_PUB_LEN);
    peer_ptx = peer_is_ptx;
    kek_cb = kek;
    irq_unlock(lock);
    atomic_set_bit(&requests, REQ_PEER);
    k_sem_give(&wake);
}
