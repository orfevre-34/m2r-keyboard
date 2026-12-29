#include "rf_proto.h"

#include <string.h>

const uint8_t rf_channels[RF_CHANNELS] = {24, 50, 75, 5, 62, 37, 78, 14};

static void derive(const uint8_t key[16], const char *label, uint8_t st, uint8_t out[16]) {
    uint8_t m[16] = {0};
    size_t n = strlen(label);

    memcpy(m, label, n);
    m[n] = st;
    rf_cmac(key, m, n + 1, out);
}

/* 同じビットが長く続く、または 01 の繰り返しに近い列は、雑音を先頭と誤認しやすい */
static bool addr_ok(uint32_t a) {
    int run = 1, longest = 1, edges = 0;
    for (int i = 1; i < 32; i++) {
        if (((a >> i) & 1) == ((a >> (i - 1)) & 1)) {
            run++;
            longest = run > longest ? run : longest;
        } else {
            run = 1;
            edges++;
        }
    }
    return longest <= 6 && edges <= 24;
}

uint16_t rf_key_id(const uint8_t key[RF_KEY_LEN]) {
    uint8_t a[16];

    derive(key, "m2r-id", 0, a);
    return a[0] | (uint16_t)a[1] << 8;
}

void rf_net_init(struct rf_net *n, const uint8_t key[RF_KEY_LEN]) {
    uint8_t a[16];

    n->id = rf_key_id(key);

    for (uint8_t st = 0; st < 3; st++) {
        derive(key, "m2r-auth", st, n->auth[st]);
        derive(key, "m2r-sess", st, n->sess[st]);
    }
    n->prefix[RF_PAIRING] = 0;
    for (uint8_t i = 0; i < 255; i++) {
        derive(key, "m2r-addr", i, a);
        uint32_t base = a[0] | (a[1] << 8) | ((uint32_t)a[2] << 16);
        memcpy(n->base, a, 3);
        n->prefix[RF_LEFT] = a[3];
        n->prefix[RF_RIGHT] = a[3] ^ 0x36; /* 左右で 4 ビット違える */
        if (addr_ok(base | ((uint32_t)n->prefix[RF_LEFT] << 24)) &&
            addr_ok(base | ((uint32_t)n->prefix[RF_RIGHT] << 24))) {
            break;
        }
    }
}

void rf_slot_key(const uint8_t master[RF_KEY_LEN], uint8_t slot, uint8_t key[RF_KEY_LEN]) {
    if (slot == 0) {
        memcpy(key, master, RF_KEY_LEN);
    } else {
        derive(master, "m2r-slot", slot, key);
    }
}

static void hs_tag(const struct rf_net *n, uint8_t st, const uint8_t *f, size_t len,
                   uint8_t tag[8]) {
    uint8_t mac[16];
    rf_cmac(n->auth[st], f, len, mac);
    memcpy(tag, mac, 8);
}

size_t rf_make_hello(const struct rf_net *n, uint8_t st, const uint8_t r[8], uint8_t *f) {
    f[0] = RF_F_HELLO;
    f[1] = 16;
    memcpy(&f[2], r, 8);
    hs_tag(n, st, f, 10, &f[10]);
    return 18;
}

bool rf_check_hello(const struct rf_net *n, uint8_t st, const uint8_t *f, uint8_t r[8]) {
    uint8_t tag[8];
    if (f[0] != RF_F_HELLO || f[1] != 16) {
        return false;
    }
    hs_tag(n, st, f, 10, tag);
    memcpy(r, &f[2], 8);
    return rf_equal(tag, &f[10], 8);
}

size_t rf_make_welcome(const struct rf_net *n, uint8_t st, const uint8_t r[8], const uint8_t d[8],
                       uint8_t *f) {
    f[0] = RF_F_WELCOME;
    f[1] = 24;
    memcpy(&f[2], r, 8);
    memcpy(&f[10], d, 8);
    hs_tag(n, st, f, 18, &f[18]);
    return 26;
}

bool rf_check_welcome(const struct rf_net *n, uint8_t st, const uint8_t *f, const uint8_t r[8],
                      uint8_t d[8]) {
    uint8_t tag[8];
    if (f[0] != RF_F_WELCOME || f[1] != 24 || !rf_equal(&f[2], r, 8)) {
        return false;
    }
    hs_tag(n, st, f, 18, tag);
    memcpy(d, &f[10], 8);
    return rf_equal(tag, &f[18], 8);
}

void rf_session_init(struct rf_session *s, const struct rf_net *n, uint8_t st, const uint8_t r[8],
                     const uint8_t d[8]) {
    uint8_t m[16];
    memcpy(m, r, 8);
    memcpy(&m[8], d, 8);
    rf_cmac(n->sess[st], m, sizeof(m), s->key);
    s->tx = s->rx = 0;
}

static void nonce_of(uint8_t type, uint8_t st, const uint8_t ctr[4], uint8_t n[RF_NONCE_LEN]) {
    memset(n, 0, RF_NONCE_LEN);
    n[0] = type; /* 種別は向きごとに違うので、両方向でノンスが重ならない */
    n[1] = st;
    memcpy(&n[2], ctr, 4);
}

size_t rf_seal(struct rf_session *s, uint8_t type, uint8_t st, const uint8_t *body, size_t len,
               uint8_t *f) {
    uint8_t nonce[RF_NONCE_LEN];

    if (s->tx == UINT32_MAX) {
        return 0;
    }
    uint32_t c = ++s->tx;
    f[0] = type;
    f[1] = (uint8_t)(RF_CTR_LEN + len + RF_MIC_LEN);
    for (int i = 0; i < 4; i++) {
        f[2 + i] = (uint8_t)(c >> (8 * i));
    }
    nonce_of(type, st, &f[2], nonce);
    rf_ccm_seal(s->key, nonce, f, 6, body, len, &f[6], &f[6 + len]);
    return RF_HDR_LEN + f[1];
}

int rf_open(struct rf_session *s, uint8_t type, uint8_t st, const uint8_t *f, uint8_t *body,
            size_t max) {
    uint8_t nonce[RF_NONCE_LEN];

    if (f[0] != type || f[1] < RF_CTR_LEN + RF_MIC_LEN) {
        return -1;
    }
    size_t len = f[1] - RF_CTR_LEN - RF_MIC_LEN;
    uint32_t c = f[2] | (f[3] << 8) | ((uint32_t)f[4] << 16) | ((uint32_t)f[5] << 24);
    if (len > max || c <= s->rx) {
        return -1;
    }
    nonce_of(type, st, &f[2], nonce);
    if (!rf_ccm_open(s->key, nonce, f, 6, &f[6], len, body, &f[6 + len])) {
        return -1;
    }
    s->rx = c;
    return (int)len;
}

void rf_arq_reset(struct rf_arq *a, bool keep_queue) {
    if (keep_queue) {
        a->q.inflight = 0;
    } else {
        rf_queue_reset(&a->q);
    }
    a->tx_seq = a->rx_seq = 0;
}

static uint8_t seq_next(uint8_t s) { return s == 255 ? 1 : s + 1; }

size_t rf_arq_fill(struct rf_arq *a, uint8_t *seq, uint8_t *buf, int64_t now) {
    *seq = 0;
    if (a->q.count == 0) {
        return 0;
    }
    if (a->q.inflight == 0) {
        a->tx_seq = seq_next(a->tx_seq);
    }
    *seq = a->tx_seq;
    return rf_queue_encode(&a->q, buf, RF_BATCH_MAX, now);
}

void rf_arq_acked(struct rf_arq *a, uint8_t ack) {
    if (a->q.inflight && ack == a->tx_seq) {
        rf_queue_pop(&a->q, a->q.inflight);
    }
}

bool rf_arq_accept(struct rf_arq *a, uint8_t seq) {
    if (seq == 0 || seq != seq_next(a->rx_seq)) {
        return false;
    }
    a->rx_seq = seq;
    return true;
}

void rf_pair_kek(const uint8_t secret[32], const uint8_t pub_ptx[RF_PUB_LEN],
                 const uint8_t pub_prx[RF_PUB_LEN], uint8_t kek[RF_KEY_LEN]) {
    static const uint8_t zero[16];
    uint8_t m[RF_PUB_LEN * 2], prk[16];

    rf_cmac(zero, secret, 32, prk);
    memcpy(m, pub_ptx, RF_PUB_LEN);
    memcpy(&m[RF_PUB_LEN], pub_prx, RF_PUB_LEN);
    rf_cmac(prk, m, sizeof(m), kek);
}
