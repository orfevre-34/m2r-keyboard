#include "rf_crypto.h"

#include <string.h>

static void shift_left(uint8_t b[16]) {
    uint8_t carry = b[0] >> 7;
    for (int i = 0; i < 15; i++) {
        b[i] = (uint8_t)((b[i] << 1) | (b[i + 1] >> 7));
    }
    b[15] = (uint8_t)((b[15] << 1) ^ (carry ? 0x87 : 0));
}

void rf_cmac(const uint8_t key[16], const uint8_t *msg, size_t len, uint8_t mac[16]) {
    uint8_t sub[16] = {0}, x[16] = {0};

    rf_aes128(key, sub, sub);
    shift_left(sub); /* K1 */

    while (len > 16) {
        for (int i = 0; i < 16; i++) {
            x[i] ^= msg[i];
        }
        rf_aes128(key, x, x);
        msg += 16;
        len -= 16;
    }
    if (len < 16) {
        shift_left(sub); /* K2 */
        x[len] ^= 0x80;
    }
    for (size_t i = 0; i < len; i++) {
        x[i] ^= msg[i];
    }
    for (int i = 0; i < 16; i++) {
        x[i] ^= sub[i];
    }
    rf_aes128(key, x, mac);
}

static void ctr_block(const uint8_t key[16], const uint8_t nonce[RF_NONCE_LEN], uint16_t n,
                      uint8_t out[16]) {
    uint8_t a[16];

    a[0] = 1; /* L - 1 */
    memcpy(&a[1], nonce, RF_NONCE_LEN);
    a[14] = (uint8_t)(n >> 8);
    a[15] = (uint8_t)n;
    rf_aes128(key, a, out);
}

static void cbc_mac(const uint8_t key[16], const uint8_t nonce[RF_NONCE_LEN], const uint8_t *aad,
                    size_t aad_len, const uint8_t *msg, size_t len, uint8_t x[16]) {
    x[0] = (uint8_t)((aad_len ? 0x40 : 0) | (((RF_MIC_LEN - 2) / 2) << 3) | 1);
    memcpy(&x[1], nonce, RF_NONCE_LEN);
    x[14] = (uint8_t)(len >> 8);
    x[15] = (uint8_t)len;
    rf_aes128(key, x, x);

    if (aad_len) {
        x[1] ^= (uint8_t)aad_len;
        for (size_t i = 0; i < aad_len; i++) {
            x[2 + i] ^= aad[i];
        }
        rf_aes128(key, x, x);
    }
    while (len) {
        size_t n = len < 16 ? len : 16;
        for (size_t i = 0; i < n; i++) {
            x[i] ^= msg[i];
        }
        rf_aes128(key, x, x);
        msg += n;
        len -= n;
    }
}

static void ctr_crypt(const uint8_t key[16], const uint8_t nonce[RF_NONCE_LEN], const uint8_t *in,
                      size_t len, uint8_t *out) {
    uint8_t s[16];

    for (size_t i = 0; i < len; i++) {
        if (i % 16 == 0) {
            ctr_block(key, nonce, (uint16_t)(i / 16 + 1), s);
        }
        out[i] = in[i] ^ s[i % 16];
    }
}

void rf_ccm_seal(const uint8_t key[16], const uint8_t nonce[RF_NONCE_LEN], const uint8_t *aad,
                 size_t aad_len, const uint8_t *in, size_t len, uint8_t *out,
                 uint8_t mic[RF_MIC_LEN]) {
    uint8_t t[16], s0[16];

    cbc_mac(key, nonce, aad, aad_len, in, len, t);
    ctr_crypt(key, nonce, in, len, out);
    ctr_block(key, nonce, 0, s0);
    for (int i = 0; i < RF_MIC_LEN; i++) {
        mic[i] = t[i] ^ s0[i];
    }
}

bool rf_ccm_open(const uint8_t key[16], const uint8_t nonce[RF_NONCE_LEN], const uint8_t *aad,
                 size_t aad_len, const uint8_t *in, size_t len, uint8_t *out,
                 const uint8_t mic[RF_MIC_LEN]) {
    uint8_t t[16], s0[16];

    ctr_crypt(key, nonce, in, len, out);
    cbc_mac(key, nonce, aad, aad_len, out, len, t);
    ctr_block(key, nonce, 0, s0);
    for (int i = 0; i < RF_MIC_LEN; i++) {
        t[i] ^= s0[i];
    }
    if (!rf_equal(t, mic, RF_MIC_LEN)) {
        memset(out, 0, len);
        return false;
    }
    return true;
}

bool rf_equal(const uint8_t *a, const uint8_t *b, size_t len) {
    uint8_t d = 0;
    for (size_t i = 0; i < len; i++) {
        d |= a[i] ^ b[i];
    }
    return d == 0;
}
