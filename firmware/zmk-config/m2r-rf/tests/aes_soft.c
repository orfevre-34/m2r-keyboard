/* ホストのテスト用 AES-128(暗号化だけ)。FIPS-197 の例で検証してから使う。 */
#include "rf_crypto.h"

#include <string.h>

static uint8_t xt(uint8_t a) { return (uint8_t)((a << 1) ^ ((a >> 7) * 0x1b)); }

static uint8_t sbox(uint8_t a) {
    static uint8_t t[256];
    static int ready;
    if (!ready) {
        uint8_t p = 1, q = 1;
        do {
            p = p ^ xt(p); /* 3 倍 */
            q ^= (uint8_t)(q << 1);
            q ^= (uint8_t)(q << 2);
            q ^= (uint8_t)(q << 4);
            if (q & 0x80) {
                q ^= 0x09; /* 3 で割る */
            }
            uint8_t x = q;
            for (int i = 1; i < 5; i++) {
                x ^= (uint8_t)((q << i) | (q >> (8 - i)));
            }
            t[p] = x ^ 0x63;
        } while (p != 1);
        t[0] = 0x63;
        ready = 1;
    }
    return t[a];
}

void rf_aes128(const uint8_t key[16], const uint8_t in[16], uint8_t out[16]) {
    uint8_t k[16], s[16], n[16], rc = 1;

    memcpy(k, key, 16);
    for (int i = 0; i < 16; i++) {
        s[i] = in[i] ^ k[i];
    }
    for (int r = 1; r <= 10; r++) {
        for (int c = 0; c < 4; c++) {
            for (int row = 0; row < 4; row++) {
                n[4 * c + row] = sbox(s[4 * ((c + row) % 4) + row]);
            }
        }
        if (r < 10) {
            for (int c = 0; c < 4; c++) {
                uint8_t *a = &n[4 * c], e = a[0] ^ a[1] ^ a[2] ^ a[3], f = a[0];
                a[0] ^= e ^ xt(a[0] ^ a[1]);
                a[1] ^= e ^ xt(a[1] ^ a[2]);
                a[2] ^= e ^ xt(a[2] ^ a[3]);
                a[3] ^= e ^ xt(a[3] ^ f);
            }
        }
        for (int i = 0; i < 4; i++) {
            k[i] ^= sbox(k[12 + (i + 1) % 4]);
        }
        k[0] ^= rc;
        rc = xt(rc);
        for (int i = 4; i < 16; i++) {
            k[i] ^= k[i - 4];
        }
        for (int i = 0; i < 16; i++) {
            s[i] = n[i] ^ k[i];
        }
    }
    memcpy(out, s, 16);
}
