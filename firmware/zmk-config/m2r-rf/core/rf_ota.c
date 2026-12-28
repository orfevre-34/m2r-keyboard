#include "rf_ota.h"

#include <string.h>

/* ---------- SHA-256(FIPS 180-4) ---------- */

static const uint32_t K[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2};

static uint32_t ror(uint32_t v, int n) { return (v >> n) | (v << (32 - n)); }

static void block(struct rf_sha256 *s, const uint8_t *p) {
    uint32_t w[64], v[8];

    for (int i = 0; i < 16; i++) {
        w[i] = (uint32_t)p[i * 4] << 24 | (uint32_t)p[i * 4 + 1] << 16 |
               (uint32_t)p[i * 4 + 2] << 8 | p[i * 4 + 3];
    }
    for (int i = 16; i < 64; i++) {
        uint32_t a = w[i - 15], b = w[i - 2];
        w[i] = w[i - 16] + (ror(a, 7) ^ ror(a, 18) ^ (a >> 3)) + w[i - 7] +
               (ror(b, 17) ^ ror(b, 19) ^ (b >> 10));
    }
    memcpy(v, s->h, sizeof(v));
    for (int i = 0; i < 64; i++) {
        uint32_t t1 = v[7] + (ror(v[4], 6) ^ ror(v[4], 11) ^ ror(v[4], 25)) +
                      ((v[4] & v[5]) ^ (~v[4] & v[6])) + K[i] + w[i];
        uint32_t t2 = (ror(v[0], 2) ^ ror(v[0], 13) ^ ror(v[0], 22)) +
                      ((v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]));
        memmove(&v[1], &v[0], 7 * sizeof(v[0]));
        v[4] += t1;
        v[0] = t1 + t2;
    }
    for (int i = 0; i < 8; i++) {
        s->h[i] += v[i];
    }
}

void rf_sha256_init(struct rf_sha256 *s) {
    static const uint32_t h[8] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                                  0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
    memcpy(s->h, h, sizeof(h));
    s->len = 0;
}

void rf_sha256_update(struct rf_sha256 *s, const uint8_t *p, size_t n) {
    while (n) {
        size_t at = s->len % 64, take = 64 - at < n ? 64 - at : n;

        memcpy(&s->buf[at], p, take);
        s->len += (uint32_t)take;
        p += take;
        n -= take;
        if (at + take == 64) {
            block(s, s->buf);
        }
    }
}

void rf_sha256_final(struct rf_sha256 *s, uint8_t out[32]) {
    static const uint8_t pad[64] = {0x80};
    uint64_t bits = (uint64_t)s->len * 8;
    uint8_t len[8];

    for (int i = 0; i < 8; i++) {
        len[i] = (uint8_t)(bits >> (56 - 8 * i));
    }
    rf_sha256_update(s, pad, 1 + (119 - s->len % 64) % 64);
    rf_sha256_update(s, len, sizeof(len));
    for (int i = 0; i < 32; i++) {
        out[i] = (uint8_t)(s->h[i / 4] >> (24 - 8 * (i % 4)));
    }
}

/* ---------- 検査 ---------- */

static uint32_t le32(const uint8_t *p) {
    return p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
}

enum rf_ota_err rf_ota_check_image(const uint8_t *image, uint32_t size, uint8_t side) {
    static const uint8_t magic[16] = RF_OTA_TAG_MAGIC;
    enum rf_ota_err err = RF_OTA_E_TAG;

    if (size < 0x200 || size > RF_OTA_SLOT || size % 4) {
        return RF_OTA_E_SIZE;
    }
    uint32_t stack = le32(image), reset = le32(image + 4);
    if (stack <= RF_OTA_RAM_START || stack > RF_OTA_RAM_END || !(reset & 1) ||
        reset <= RF_OTA_APP || reset >= RF_OTA_APP + size) {
        return RF_OTA_E_IMAGE;
    }
    for (uint32_t i = 0; i + sizeof(struct rf_ota_tag) <= size; i += 4) {
        struct rf_ota_tag t;

        if (image[i] != 'M' || memcmp(&image[i], magic, sizeof(magic))) {
            continue;
        }
        memcpy(&t, &image[i], sizeof(t));
        if (t.proto < RF_OTA_PROTO || t.base != RF_OTA_APP) {
            continue; /* 上の magic など、情報の本体ではないもの */
        }
        if (t.side == side) {
            return RF_OTA_OK;
        }
        err = RF_OTA_E_SIDE;
    }
    return err;
}

bool rf_ota_boot_settings_ok(const uint8_t s[8]) {
    /* [bank_0 2][bank_0_crc 2][bank_1 2][予約 2]。bank_1 = 0xaa はブートローダーの更新の途中 */
    return s[0] == 1 && s[1] == 0 && !(s[4] == 0xaa && s[5] == 0);
}

bool rf_ota_boot_crc_clear(const uint8_t s[8], uint32_t *word) {
    *word = s[0] | (uint32_t)s[1] << 8;
    return s[2] || s[3];
}

/* ---------- 受信 ---------- */

static uint32_t pages(uint32_t size) { return (size + RF_OTA_PAGE - 1) / RF_OTA_PAGE; }

static void report(struct rf_ota *o) {
    struct rf_ota_state s = {
        .kind = 1,
        .proto = RF_OTA_PROTO,
        .session = o->session,
        .phase = o->phase,
        .err = o->err,
        .side = o->side,
        .battery = o->io->battery(o->ctx),
        .blocked = o->io->blocked(o->ctx),
        .size = o->size,
        .next = o->next,
        .work = o->work,
        .up_ms = o->io->uptime_ms(o->ctx),
    };
    o->io->send(o->ctx, &s, sizeof(s));
}

static void set(struct rf_ota *o, enum rf_ota_phase phase, enum rf_ota_err err) {
    o->phase = phase;
    o->err = err;
    o->work = 0;
    report(o);
}

void rf_ota_init(struct rf_ota *o, uint8_t side, const struct rf_ota_io *io, void *ctx) {
    memset(o, 0, sizeof(*o));
    o->side = side;
    o->io = io;
    o->ctx = ctx;
}

static void begin(struct rf_ota *o, const uint8_t *second) {
    uint8_t want[32];

    memcpy(want, o->pending, 16);
    memcpy(&want[16], second, 16);
    o->pending_ok = false;
    if (o->phase == RF_OTA_SWAPPING) {
        return;
    }
    if (o->phase != RF_OTA_IDLE && o->phase != RF_OTA_FAILED && o->size == o->pending_size &&
        !memcmp(o->want, want, sizeof(want))) {
        o->session = o->pending_session; /* 同じファイルなので続きから */
        o->err = RF_OTA_OK;
        o->gap_told = false;
        report(o);
        return;
    }
    memcpy(o->want, want, sizeof(want));
    o->session = o->pending_session;
    o->size = o->pending_size;
    o->next = 0;
    o->gap_told = false;
    if (o->pending_side != o->side) {
        set(o, RF_OTA_FAILED, RF_OTA_E_SIDE);
    } else if (o->size < 0x200 || o->size > RF_OTA_SLOT || o->size % 4) {
        set(o, RF_OTA_FAILED, RF_OTA_E_SIZE);
    } else if (o->io->blocked(o->ctx)) {
        set(o, RF_OTA_FAILED, o->io->blocked(o->ctx));
    } else {
        set(o, RF_OTA_ERASING, RF_OTA_OK);
    }
}

static void data(struct rf_ota *o, const uint8_t *d, size_t len) {
    uint16_t index = (uint16_t)(d[0] | d[1] << 8);
    uint32_t at = (uint32_t)o->next * RF_OTA_CHUNK;

    if (o->phase != RF_OTA_RECEIVING) {
        return;
    }
    uint32_t want = o->size - at < RF_OTA_CHUNK ? o->size - at : RF_OTA_CHUNK;
    if (index != o->next || len - 2 != want) {
        /* 抜けの後に届く分のすべてに返事をすると混むので、1 回だけ知らせる */
        if (!o->gap_told) {
            o->gap_told = true;
            report(o);
        }
        return;
    }
    if (!o->io->write(o->ctx, RF_OTA_STAGE + at, d + 2, want)) {
        set(o, RF_OTA_FAILED, RF_OTA_E_FLASH);
        return;
    }
    o->gap_told = false;
    o->next++;
    if (at + want == o->size) {
        rf_sha256_init(&o->sha);
        set(o, RF_OTA_VERIFYING, RF_OTA_OK);
    } else if (o->next % RF_OTA_REPORT_EVERY == 0) {
        report(o);
    }
}

void rf_ota_record(struct rf_ota *o, const uint8_t *d, size_t len) {
    if (len < 2) {
        return;
    }
    const uint8_t *body = d + 2;
    size_t n = len - 2;

    switch (d[0]) {
    case RF_OTA_POLL:
        o->gap_told = false;
        report(o);
        return;
    case RF_OTA_BEGIN:
        if (n == 22) {
            o->pending_session = d[1];
            o->pending_side = body[0];
            o->pending_size = le32(&body[2]);
            memcpy(o->pending, &body[6], 16);
            o->pending_ok = true;
        }
        return;
    case RF_OTA_BEGIN2:
        if (n == 16 && o->pending_ok && d[1] == o->pending_session) {
            begin(o, body);
        }
        return;
    case RF_OTA_DIGEST:
        if (n == 4 && o->run_size && o->run_size == le32(body) && d[1] == o->pending_session) {
            return; /* 計算中に同じ依頼が来た。最初からやり直すと、いつまでも終わらない */
        }
        if (n == 4 && le32(body) && le32(body) <= RF_OTA_SLOT && o->phase != RF_OTA_VERIFYING) {
            o->run_size = le32(body);
            o->run_done = 0;
            o->pending_session = d[1];
            o->pending_ok = false;
            rf_sha256_init(&o->sha);
        }
        return;
    default:
        break;
    }
    if (d[1] != o->session) {
        return; /* 前の更新の残り */
    }
    switch (d[0]) {
    case RF_OTA_DATA:
        if (n > 2) {
            data(o, body, n);
        }
        break;
    case RF_OTA_ABORT:
        if (o->phase != RF_OTA_SWAPPING) {
            set(o, RF_OTA_IDLE, RF_OTA_OK);
        }
        break;
    case RF_OTA_SWAP:
        if (o->phase != RF_OTA_READY) {
            report(o);
        } else if (o->io->battery(o->ctx) < RF_OTA_MIN_BATTERY) {
            /* 受信した内容は残す。充電した後にやり直せる */
            o->err = RF_OTA_E_BATTERY;
            report(o);
        } else if (o->io->blocked(o->ctx)) {
            set(o, RF_OTA_FAILED, o->io->blocked(o->ctx));
        } else if (!o->io->unlock(o->ctx)) {
            set(o, RF_OTA_FAILED, RF_OTA_E_BOOT);
        } else {
            set(o, RF_OTA_SWAPPING, RF_OTA_OK);
        }
        break;
    }
}

static void verify(struct rf_ota *o) {
    uint32_t at = (uint32_t)o->work * RF_OTA_PAGE;
    uint8_t got[32];

    if (at < o->size) {
        uint32_t n = o->size - at < RF_OTA_PAGE ? o->size - at : RF_OTA_PAGE;
        rf_sha256_update(&o->sha, o->io->map(o->ctx, RF_OTA_STAGE + at), n);
        o->work++;
        return;
    }
    rf_sha256_final(&o->sha, got);
    if (memcmp(got, o->want, sizeof(got))) {
        set(o, RF_OTA_FAILED, RF_OTA_E_HASH);
        return;
    }
    enum rf_ota_err err =
        rf_ota_check_image(o->io->map(o->ctx, RF_OTA_STAGE), o->size, o->side);
    set(o, err ? RF_OTA_FAILED : RF_OTA_READY, err);
}

bool rf_ota_step(struct rf_ota *o) {
    if (o->phase == RF_OTA_ERASING) {
        if (!o->io->erase(o->ctx, RF_OTA_STAGE + (uint32_t)o->work * RF_OTA_PAGE)) {
            set(o, RF_OTA_FAILED, RF_OTA_E_FLASH);
        } else if (++o->work >= pages(o->size)) {
            set(o, RF_OTA_RECEIVING, RF_OTA_OK);
        } else if (o->work % 4 == 0) {
            report(o);
        }
        return o->phase == RF_OTA_ERASING;
    }
    if (o->phase == RF_OTA_VERIFYING) {
        o->run_size = 0;
        verify(o);
        return o->phase == RF_OTA_VERIFYING;
    }
    if (o->run_size) {
        uint32_t left = o->run_size - o->run_done, n = left < RF_OTA_PAGE ? left : RF_OTA_PAGE;
        rf_sha256_update(&o->sha, o->io->map(o->ctx, RF_OTA_APP + o->run_done), n);
        o->run_done += n;
        if (o->run_done == o->run_size) {
            struct rf_ota_digest r = {.kind = 2, .session = o->pending_session, .size = o->run_size};
            uint8_t sha[32];

            rf_sha256_final(&o->sha, sha);
            memcpy(r.sha, sha, sizeof(r.sha));
            o->run_size = 0;
            o->io->send(o->ctx, &r, sizeof(r));
        }
        return o->run_size != 0;
    }
    return false;
}
