/*
 * ファームウェア更新(core/rf_ota.c)、入れ替えの手順(core/rf_swap.h)、起動時のキー(core/rf_boot.c)の
 * ホストテスト。フラッシュは配列で、「1 から 0 にしか書けない」「消去はページ単位」を再現する。
 */
#include <stdio.h>
#include <string.h>

#include "rf_boot.h"
#include "rf_ota.h"
#include "rf_swap.h"
#include "test_ota.h"

static int checks, failures;
#define CHECK(c, ...)                                                                              \
    do {                                                                                           \
        checks++;                                                                                  \
        if (!(c)) {                                                                                \
            failures++;                                                                            \
            printf("  NG %s:%d %s ", __FILE__, __LINE__, #c);                                      \
            printf(__VA_ARGS__);                                                                   \
            printf("\n");                                                                          \
        }                                                                                          \
    } while (0)

static uint32_t seed = 2463534242u;
static uint32_t rnd(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed;
}

/* ---------- フラッシュ ---------- */

#define FLASH_SIZE 0x100000u
static uint8_t flash[FLASH_SIZE];
static long budget; /* 電源が切れるまでの操作の数。負なら切れない */
static bool dead;
static int bad_writes;      /* この回数だけ、書き込みを 1 ビット誤る */
static uint32_t stuck_addr; /* 0 でなければ、ここは常に書き込めない */

static bool alive(void) {
    if (budget == 0) {
        dead = true;
    }
    if (budget > 0) {
        budget--;
    }
    return !dead;
}

/* 更新で触ってよいのは、前半(入れ替え)と後半(受信)だけ */
static void in_range(uint32_t addr, size_t len) {
    CHECK(addr >= RF_OTA_APP && addr + len <= RF_OTA_STAGE + RF_OTA_SLOT, "範囲外 %x", addr);
}

static void f_erase(uint32_t addr) {
    in_range(addr, RF_OTA_PAGE);
    CHECK(addr % RF_OTA_PAGE == 0, "ページの境界 %x", addr);
    if (dead) {
        return;
    }
    if (!alive()) { /* 消去の途中で切れると、内容は不定になる */
        for (uint32_t i = 0; i < RF_OTA_PAGE; i++) {
            flash[addr + i] |= (uint8_t)rnd();
        }
        return;
    }
    memset(&flash[addr], 0xff, RF_OTA_PAGE);
}

static void f_write(uint32_t addr, uint32_t word) {
    in_range(addr, 4);
    CHECK(addr % 4 == 0, "4 バイトの境界 %x", addr);
    if (dead) {
        return;
    }
    if (!alive()) { /* 書き込みの途中で切れると、一部のビットだけが 0 になる */
        word |= rnd();
    }
    if (bad_writes && addr > RF_OTA_APP + 8) {
        bad_writes--;
        word ^= 1;
    }
    for (int i = 0; i < 4; i++) {
        if (addr != stuck_addr) {
            flash[addr + (uint32_t)i] &= (uint8_t)(word >> (8 * i));
        }
    }
}

static uint32_t f_read(uint32_t addr) {
    return flash[addr] | (uint32_t)flash[addr + 1] << 8 | (uint32_t)flash[addr + 2] << 16 |
           (uint32_t)flash[addr + 3] << 24;
}

#define SWAP_ERASE(a) f_erase(a)
#define SWAP_WRITE(a, w) f_write(a, w)
#define SWAP_READ(a) f_read(a)

/* ブートローダー 0.9.2 の bootloader_app_is_valid。bank_0 = 1、bank_0_crc = 0 の場合 */
static bool boot_valid(void) {
    return f_read(RF_OTA_APP) != 0xffffffff || f_read(RF_OTA_APP + 4) != 0xffffffff;
}

/* ---------- ファームウェアの見本 ---------- */

static uint8_t old_image[0x40000], new_image[RF_OTA_SLOT];

static void make_image(uint8_t *img, uint32_t size, int side) {
    struct rf_ota_tag tag = {
        .magic = RF_OTA_TAG_MAGIC, .proto = RF_OTA_PROTO, .side = (uint8_t)side, .base = RF_OTA_APP};
    uint32_t stack = 0x20008000, reset = RF_OTA_APP + 0x1d5;

    for (uint32_t i = 0; i < size; i++) {
        img[i] = (uint8_t)rnd();
    }
    memset(&img[size / 2], 0xff, 300); /* 書き込みを省く値も含める */
    memcpy(img, &stack, 4);
    memcpy(img + 4, &reset, 4);
    if (side) {
        /* 照合用の定数(情報の本体ではないもの)が先に見つかっても読み飛ばす */
        memcpy(img + 0x400, tag.magic, 16);
        memcpy(img + 0x800, &tag, sizeof(tag));
    }
}

static void sha(const uint8_t *p, uint32_t n, uint8_t out[32]) {
    struct rf_sha256 s;

    rf_sha256_init(&s);
    for (uint32_t i = 0; i < n;) { /* 分け方によらず同じ値になる */
        uint32_t k = 1 + rnd() % 200;
        k = k > n - i ? n - i : k;
        rf_sha256_update(&s, p + i, k);
        i += k;
    }
    rf_sha256_final(&s, out);
}

/* ---------- 1. SHA-256 と検査 ---------- */

static void hex(const char *s, uint8_t *out) {
    for (unsigned v; *s && sscanf(s, "%2x", &v) == 1; s += 2) {
        *out++ = (uint8_t)v;
    }
}

static void test_sha(void) {
    static uint8_t a[1000000];
    uint8_t want[32], got[32];

    sha((const uint8_t *)"abc", 3, got);
    hex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", want);
    CHECK(!memcmp(got, want, 32), "FIPS 180-4 abc");
    sha(a, 0, got);
    hex("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", want);
    CHECK(!memcmp(got, want, 32), "空");
    sha((const uint8_t *)"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq", 56, got);
    hex("248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1", want);
    CHECK(!memcmp(got, want, 32), "56 バイト(長さが次のブロックに入る)");
    memset(a, 'a', sizeof(a));
    sha(a, sizeof(a), got);
    hex("cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0", want);
    CHECK(!memcmp(got, want, 32), "a が 100 万個");
}

static void test_check_image(void) {
    uint32_t n = 0x5000;

    make_image(new_image, n, 1);
    CHECK(rf_ota_check_image(new_image, n, 1) == RF_OTA_OK, "左");
    CHECK(rf_ota_check_image(new_image, n, 2) == RF_OTA_E_SIDE, "左右の取り違え");
    CHECK(rf_ota_check_image(new_image, n + 1, 1) == RF_OTA_E_SIZE, "4 の倍数でない");
    CHECK(rf_ota_check_image(new_image, RF_OTA_SLOT + 4, 1) == RF_OTA_E_SIZE, "大きすぎる");
    CHECK(rf_ota_check_image(new_image, 0x100, 1) == RF_OTA_E_SIZE, "小さすぎる");
    make_image(new_image, n, 0);
    CHECK(rf_ota_check_image(new_image, n, 1) == RF_OTA_E_TAG, "2.4GHz に対応しないファームウェア");
    make_image(new_image, n, 1);
    new_image[4] &= 0xfe;
    CHECK(rf_ota_check_image(new_image, n, 1) == RF_OTA_E_IMAGE, "リセットベクター");
    make_image(new_image, n, 1);
    memset(new_image, 0xff, 4);
    CHECK(rf_ota_check_image(new_image, n, 1) == RF_OTA_E_IMAGE, "スタック");
    make_image(new_image, n, 1);
    new_image[0x800 + 20] ^= 1; /* 別のアドレスで動くもの */
    CHECK(rf_ota_check_image(new_image, n, 1) == RF_OTA_E_TAG, "アドレスの違い");

    static const struct {
        uint8_t s[8];
        bool ok;
    } b[] = {{{1, 0, 0, 0, 0, 0}, true},          {{1, 0, 0, 0, 0xff, 0}, true},
             {{1, 0, 0x34, 0x12, 0xff, 0}, true}, /* シリアル DFU や OTA で書いた機体 */
             {{0xff, 0xff, 0xff, 0xff}, false},    /* 設定がない */
             {{0xfe, 0, 0, 0}, false},             {{1, 0, 0, 0, 0xaa, 0}, false}};
    for (size_t i = 0; i < sizeof(b) / sizeof(b[0]); i++) {
        CHECK(rf_ota_boot_settings_ok(b[i].s) == b[i].ok, "ブートローダーの設定 %zu", i);
    }

    uint32_t word;
    CHECK(!rf_ota_boot_crc_clear(b[0].s, &word), "UF2 で書いた機体では書き換えない");
    for (uint32_t crc = 1; crc <= UINT16_MAX; crc++) {
        uint8_t s[8] = {1, 0, (uint8_t)crc, (uint8_t)(crc >> 8), 0xff, 0};
        uint32_t old;

        memcpy(&old, s, 4);
        CHECK(rf_ota_boot_crc_clear(s, &word), "照合を外す");
        old &= word; /* フラッシュへの書き込みは、1 を 0 にするだけ */
        memcpy(s, &old, 4);
        CHECK(rf_ota_boot_settings_ok(s) && !rf_ota_boot_crc_clear(s, &word), "消去せずに照合を外せる");
    }
}

/* ---------- 2. 受信 ---------- */

static struct rf_ota_state last;
static struct rf_ota_digest digest;
static int n_state, n_digest;
static uint8_t battery;
static enum rf_ota_err blocked;
static uint32_t uptime;
static bool fail_erase, fail_unlock;
static int n_unlock;
static uint32_t fail_write_at;

static bool io_erase(void *c, uint32_t a) {
    (void)c;
    CHECK(a >= RF_OTA_STAGE, "動作中のアプリは消さない %x", a);
    f_erase(a);
    return !fail_erase;
}
static bool io_write(void *c, uint32_t a, const uint8_t *d, size_t n) {
    (void)c;
    CHECK(a >= RF_OTA_STAGE && n % 4 == 0, "動作中のアプリには書かない %x", a);
    for (size_t i = 0; i < n; i += 4) {
        uint32_t w;
        memcpy(&w, d + i, 4);
        CHECK(f_read(a + (uint32_t)i) == 0xffffffff, "消去済みの場所にだけ書く %x", a);
        f_write(a + (uint32_t)i, w);
    }
    return a != fail_write_at;
}
static const uint8_t *io_map(void *c, uint32_t a) { return (void)c, &flash[a]; }
static void (*forward)(const void *d, uint8_t n);
static void io_send(void *c, const void *d, uint8_t n) {
    (void)c;
    if (forward) {
        forward(d, n);
        return;
    }
    if (*(const uint8_t *)d == 1) {
        CHECK(n == sizeof(last), "長さ");
        memcpy(&last, d, sizeof(last));
        n_state++;
    } else {
        CHECK(n == sizeof(digest), "長さ");
        memcpy(&digest, d, sizeof(digest));
        n_digest++;
    }
}
static uint8_t io_battery(void *c) { return (void)c, battery; }
static enum rf_ota_err io_blocked(void *c) { return (void)c, blocked; }
static bool io_unlock(void *c) { return (void)c, n_unlock++, !fail_unlock; }
static uint32_t io_uptime(void *c) { return (void)c, uptime; }
static const struct rf_ota_io IO = {io_erase, io_write, io_map, io_send, io_battery, io_blocked, io_uptime,
                                    io_unlock};

static struct rf_ota dev;

static void reset_dev(uint8_t side) {
    memset(flash, 0xff, sizeof(flash));
    make_image(old_image, sizeof(old_image), side);
    memcpy(&flash[RF_OTA_APP], old_image, sizeof(old_image));
    memset(&flash[RF_OTA_STAGE], 0x5a, RF_OTA_SLOT); /* 前の更新の残り */
    budget = -1;
    dead = false;
    bad_writes = 0;
    stuck_addr = 0;
    battery = 80;
    blocked = RF_OTA_OK;
    fail_erase = fail_unlock = false;
    n_unlock = 0;
    fail_write_at = 0;
    rf_ota_init(&dev, side, &IO, NULL);
}

static void op(uint8_t code, uint8_t session, const void *body, size_t n) {
    uint8_t d[28] = {code, session};

    if (n) {
        memcpy(d + 2, body, n);
    }
    rf_ota_record(&dev, d, n + 2);
}
static void begin(uint8_t session, uint8_t side, uint32_t size, const uint8_t hash[32]) {
    uint8_t b[22] = {side, 0};

    memcpy(b + 2, &size, 4);
    memcpy(b + 6, hash, 16);
    op(RF_OTA_BEGIN, session, b, 22);
    op(RF_OTA_BEGIN2, session, hash + 16, 16);
}
static void work(void) {
    while (rf_ota_step(&dev)) {
    }
}
static size_t chunk(uint8_t *b, const uint8_t *img, uint32_t size, uint32_t index) {
    uint32_t at = index * RF_OTA_CHUNK, n = size - at < RF_OTA_CHUNK ? size - at : RF_OTA_CHUNK;

    b[0] = (uint8_t)index;
    b[1] = (uint8_t)(index >> 8);
    memcpy(b + 2, img + at, n);
    return n + 2;
}
static void send_chunk(uint8_t session, uint32_t size, uint32_t index) {
    uint8_t b[26];
    size_t n = chunk(b, new_image, size, index);

    op(RF_OTA_DATA, session, b, n);
}
static uint32_t chunks(uint32_t size) { return (size + RF_OTA_CHUNK - 1) / RF_OTA_CHUNK; }
static void old_untouched(const char *what) {
    CHECK(!memcmp(&flash[RF_OTA_APP], old_image, sizeof(old_image)), "%s: 動作中のアプリが変わった", what);
}

static void test_receive(void) {
    static const uint32_t sizes[] = {0x200, 0x1000, 0x1004, 0x5678, RF_OTA_SLOT - 256, RF_OTA_SLOT};
    uint8_t hash[32];

    for (size_t k = 0; k < sizeof(sizes) / sizeof(sizes[0]); k++) {
        uint32_t size = sizes[k], total = chunks(size);

        reset_dev(2);
        make_image(new_image, size < 0x1000 ? 0x1000 : size, 2);
        if (size < 0x1000) { /* 小さい見本では、情報を手前に置く */
            memcpy(new_image + 0x100, new_image + 0x800, sizeof(struct rf_ota_tag));
        }
        sha(new_image, size, hash);
        begin(7, 2, size, hash);
        CHECK(last.phase == RF_OTA_ERASING && last.session == 7 && last.size == size, "消去");
        send_chunk(7, size, 0); /* 消去が終わる前のデータは受け付けない */
        CHECK(dev.next == 0, "消去中のデータ");
        work();
        CHECK(last.phase == RF_OTA_RECEIVING && last.next == 0, "受信の開始");
        for (uint32_t i = 0; i < total; i++) {
            send_chunk(7, size, i);
        }
        CHECK(last.phase == RF_OTA_VERIFYING && last.next == total, "受信の終わり %u", last.next);
        work();
        CHECK(last.phase == RF_OTA_READY && !last.err, "大きさ %x: 検証 %d %d", size, last.phase, last.err);
        CHECK(!memcmp(&flash[RF_OTA_STAGE], new_image, size), "内容");
        old_untouched("受信");
        op(RF_OTA_SWAP, 7, NULL, 0);
        CHECK(last.phase == RF_OTA_SWAPPING, "入れ替えの開始");
        op(RF_OTA_ABORT, 7, NULL, 0);
        CHECK(dev.phase == RF_OTA_SWAPPING, "入れ替えが始まったら中止しない");
    }
}

/* 損失・重複・順序の乱れ・前の更新の残りが混ざっても、正しい内容だけを受け取る */
static void test_receive_disorder(void) {
    uint8_t hash[32];
    uint32_t size = 0x4320, total = chunks(size);

    for (int round = 0; round < 60; round++) {
        reset_dev(1);
        make_image(new_image, size, 1);
        sha(new_image, size, hash);
        begin(1, 1, size, hash);
        work();
        uint32_t sent = 0;
        for (long guard = 0; dev.phase == RF_OTA_RECEIVING && guard < 200000; guard++) {
            if (sent >= total || sent > dev.next + 12u || rnd() % 60 == 0) {
                op(RF_OTA_POLL, 1, NULL, 0); /* 次に必要な位置を聞いて、そこから送り直す */
                sent = last.next;
            }
            uint32_t r = rnd() % 100;
            if (r < 10) {
                /* 届かない */
            } else if (r < 15) {
                send_chunk(1, size, sent);
                send_chunk(1, size, sent);
            } else if (r < 20) {
                send_chunk(1, size, rnd() % total);
                send_chunk(1, size, sent);
            } else if (r < 25) {
                send_chunk(9, size, dev.next); /* 別の番号 */
            } else {
                send_chunk(1, size, sent);
            }
            sent++;
        }
        work();
        CHECK(last.phase == RF_OTA_READY, "%d 回目: %d %d", round, last.phase, last.err);
        CHECK(!memcmp(&flash[RF_OTA_STAGE], new_image, size), "内容");
        old_untouched("順序の乱れ");
    }
}

static void test_resume_and_abort(void) {
    uint8_t hash[32], other[32];
    uint32_t size = 0x3000, total = chunks(size);

    reset_dev(1);
    make_image(new_image, size, 1);
    sha(new_image, size, hash);
    begin(1, 1, size, hash);
    work();
    for (uint32_t i = 0; i < 200; i++) {
        send_chunk(1, size, i);
    }
    begin(2, 1, size, hash); /* Console が起動し直した */
    CHECK(last.phase == RF_OTA_RECEIVING && last.next == 200 && last.session == 2, "続きから %u", last.next);
    send_chunk(1, size, 200);
    CHECK(dev.next == 200, "前の更新の残りは受け付けない");
    for (uint32_t i = 200; i < total; i++) {
        send_chunk(2, size, i);
    }
    work();
    CHECK(last.phase == RF_OTA_READY, "再開後の検証");
    begin(3, 1, size, hash);
    CHECK(last.phase == RF_OTA_READY && last.session == 3, "受信済みなら送り直さない");

    battery = 5;
    op(RF_OTA_SWAP, 3, NULL, 0);
    CHECK(last.phase == RF_OTA_READY && last.err == RF_OTA_E_BATTERY, "電池が少なければ入れ替えない");
    battery = 100;
    op(RF_OTA_SWAP, 2, NULL, 0);
    CHECK(dev.phase == RF_OTA_READY, "番号の違う指示では入れ替えない");
    CHECK(n_unlock == 0, "入れ替えを始めるまでは照合を外さない");
    struct rf_ota ready = dev;
    fail_unlock = true;
    op(RF_OTA_SWAP, 3, NULL, 0);
    CHECK(last.phase == RF_OTA_FAILED && last.err == RF_OTA_E_BOOT, "照合を外せなければ入れ替えない");
    dev = ready;
    fail_unlock = false;
    op(RF_OTA_SWAP, 3, NULL, 0);
    CHECK(dev.phase == RF_OTA_SWAPPING && n_unlock == 2, "照合を外してから入れ替える");
    dev = ready;
    op(RF_OTA_ABORT, 3, NULL, 0);
    CHECK(last.phase == RF_OTA_IDLE, "中止");
    op(RF_OTA_SWAP, 3, NULL, 0);
    CHECK(dev.phase == RF_OTA_IDLE, "中止した後は入れ替えない");

    memcpy(other, hash, 32);
    other[31] ^= 1;
    begin(4, 1, size, hash);
    work();
    send_chunk(4, size, 0);
    begin(5, 1, size, other);
    CHECK(last.phase == RF_OTA_ERASING && last.next == 0, "別のファイルなら最初から");
    /* 前半と後半の番号が違えば始めない */
    uint8_t b[22] = {1, 0};
    memcpy(b + 2, &size, 4);
    op(RF_OTA_BEGIN, 6, b, 22);
    op(RF_OTA_BEGIN2, 7, hash, 16);
    CHECK(dev.session == 5, "番号の違う開始");
    old_untouched("再開と中止");
}

static void test_reject(void) {
    uint8_t hash[32];
    uint32_t size = 0x3000, total = chunks(size);

    reset_dev(1);
    make_image(new_image, size, 1);
    sha(new_image, size, hash);
    begin(1, 2, size, hash);
    CHECK(last.phase == RF_OTA_FAILED && last.err == RF_OTA_E_SIDE, "右用の指定を左が拒否する");
    begin(2, 1, RF_OTA_SLOT + 4, hash);
    CHECK(last.err == RF_OTA_E_SIZE, "大きすぎる");
    blocked = RF_OTA_E_BOOT;
    begin(3, 1, size, hash);
    CHECK(last.err == RF_OTA_E_BOOT && last.blocked == RF_OTA_E_BOOT, "CRC を照合する機体");
    blocked = RF_OTA_OK;
    CHECK(flash[RF_OTA_STAGE] == 0x5a, "拒否したら消去しない");

    /* 指定は左でも、中身が右用・未対応・壊れている場合は、受信後の検証で拒否する */
    for (int k = 0; k < 4; k++) {
        static const int want[] = {RF_OTA_E_SIDE, RF_OTA_E_TAG, RF_OTA_E_HASH, RF_OTA_E_HASH};
        reset_dev(1);
        make_image(new_image, size, k == 0 ? 2 : k == 1 ? 0 : 1);
        sha(new_image, size, hash);
        begin(4, 1, size, hash);
        work();
        for (uint32_t i = 0; i < total; i++) {
            if (k == 2 && i == 77) {
                new_image[i * RF_OTA_CHUNK] ^= 4; /* 途中で壊れたデータ */
            }
            if (k == 3 && i == 77) {
                stuck_addr = RF_OTA_STAGE + i * RF_OTA_CHUNK; /* 書き込めなかった */
            }
            send_chunk(4, size, i);
        }
        work();
        CHECK(last.phase == RF_OTA_FAILED && last.err == want[k], "%d: %d", k, last.err);
        op(RF_OTA_SWAP, 4, NULL, 0);
        CHECK(dev.phase == RF_OTA_FAILED && n_unlock == 0, "拒否した内容には入れ替えない");
        old_untouched("拒否");
    }
    reset_dev(1);
    fail_erase = true;
    begin(5, 1, size, hash);
    work();
    CHECK(last.err == RF_OTA_E_FLASH, "消去の失敗");
    fail_erase = false;
    begin(6, 1, size, hash);
    work();
    fail_write_at = RF_OTA_STAGE + 5 * RF_OTA_CHUNK;
    for (uint32_t i = 0; i < 10; i++) {
        send_chunk(6, size, i);
    }
    CHECK(last.phase == RF_OTA_FAILED && last.err == RF_OTA_E_FLASH, "書き込みの失敗");

    for (int i = 0; i < 200000; i++) { /* でたらめな要求 */
        uint8_t d[28];
        for (int j = 0; j < 28; j++) {
            d[j] = (uint8_t)rnd();
        }
        d[0] = (uint8_t)(rnd() % 9);
        rf_ota_record(&dev, d, rnd() % 29);
        rf_ota_step(&dev);
        CHECK(dev.phase != RF_OTA_SWAPPING, "でたらめな要求で入れ替えない");
    }
    old_untouched("でたらめな要求");
}

static void test_digest(void) {
    uint8_t hash[32];
    uint32_t size = 0x12340;

    reset_dev(2);
    sha(old_image, size, hash);
    op(RF_OTA_DIGEST, 33, &size, 4);
    work();
    CHECK(n_digest == 1 && digest.session == 33 && digest.size == size && !memcmp(digest.sha, hash, 16),
          "動作中のアプリの SHA-256");

    /* 計算が終わる前に何度も聞かれても、1 回分の手間で終わる */
    reset_dev(2);
    sha(old_image, size, hash);
    int steps = 0;
    do {
        op(RF_OTA_DIGEST, 34, &size, 4);
    } while (rf_ota_step(&dev) && ++steps < 1000);
    CHECK(n_digest == 2 && steps < (int)(size / RF_OTA_PAGE + 1) && !memcmp(digest.sha, hash, 16),
          "計算中の同じ依頼でやり直さない");
}

/* ---------- 3. 入れ替え ---------- */

static bool swap_run(uint32_t size) {
    bool done;

    SWAP_RUN(size, done);
    return done;
}

static void stage(uint32_t size) {
    reset_dev(1);
    memset(&flash[RF_OTA_STAGE], 0xff, RF_OTA_SLOT);
    memcpy(&flash[RF_OTA_STAGE], new_image, size);
}

static void test_swap(void) {
    static uint8_t before[FLASH_SIZE];
    uint32_t size = 0x2a00;
    int half = 0;

    make_image(new_image, size, 1);
    stage(size);
    memcpy(before, flash, sizeof(flash));
    budget = 1000000000;
    CHECK(swap_run(size), "入れ替え");
    long steps = 1000000000 - budget;
    CHECK(!memcmp(&flash[RF_OTA_APP], new_image, size) && boot_valid(), "新しいアプリ");
    CHECK(!memcmp(flash, before, RF_OTA_APP), "SoftDevice の領域");
    CHECK(!memcmp(&flash[RF_OTA_STAGE], &before[RF_OTA_STAGE], FLASH_SIZE - RF_OTA_STAGE),
          "受信した内容、storage、ブートローダーの領域");

    /* すべての時点の電源断。古いまま、書き込みモードに残る、新しいアプリ、のどれかになる */
    for (long cut = 0; cut <= steps; cut++) {
        stage(size);
        budget = cut;
        swap_run(size);
        bool is_new = !memcmp(&flash[RF_OTA_APP], new_image, size);
        if (cut == steps) {
            CHECK(is_new, "最後まで終わった");
        } else if (cut == 0) {
            /* 最初の消去の途中。先頭 2 ワードの一部のビットが残りうる */
        } else if (boot_valid() && !is_new) {
            half++;
            CHECK(cut >= steps - 2, "%ld / %ld で、途中のアプリが有効と判定される", cut, steps);
        }
    }
    CHECK(half <= 2, "半端な状態で有効と判定される時点 %d", half);
    printf("  電源断 %ld 時点: 途中のアプリが有効と判定されるのは最後の 2 ワードの間だけ(%d 時点)\n",
           steps, half);

    /* 一時的な書き込みの誤りは、そのページをやり直す */
    stage(size);
    bad_writes = 1;
    CHECK(swap_run(size) && !memcmp(&flash[RF_OTA_APP], new_image, size), "書き込みのやり直し");
    /* 直らなければ、先頭を消したままにして UF2 の書き込みモードに残す */
    static const uint32_t stuck[] = {RF_OTA_APP, RF_OTA_APP + 4, RF_OTA_APP + 0x104, RF_OTA_APP + 0x1100};
    for (size_t i = 0; i < 4; i++) {
        stage(size);
        stuck_addr = stuck[i];
        CHECK(!swap_run(size) && !boot_valid(), "書けない場所 %x", stuck[i]);
    }
    stuck_addr = 0;

    /* 上限の大きさでも、受信した内容と重ならない */
    make_image(new_image, RF_OTA_SLOT, 1);
    stage(RF_OTA_SLOT);
    CHECK(swap_run(RF_OTA_SLOT) && !memcmp(&flash[RF_OTA_APP], new_image, RF_OTA_SLOT), "上限の大きさ");
    CHECK(!memcmp(&flash[RF_OTA_STAGE], new_image, RF_OTA_SLOT), "上限の大きさの受信内容");
}

/* ---------- 4. 起動時のキー ---------- */

static void test_boot_key(void) {
    static const struct {
        uint32_t reas;
        bool button;
        const char *what;
    } r[] = {{0x1, true, "リセットボタン"},     {0, false, "電源投入"},
             {0x4, false, "ソフトリセット"},     {0x10000, false, "ディープスリープからの復帰"},
             {0x100000, false, "USB での復帰"}, {0x5, false, "ボタンとソフトリセットの両方"},
             {0x2, false, "ウォッチドッグ"},     {0x8, false, "ロックアップ"}};
    struct rf_boot b;

    for (size_t i = 0; i < sizeof(r) / sizeof(r[0]); i++) {
        CHECK(rf_boot_by_button(r[i].reas) == r[i].button, "%s", r[i].what);
        rf_boot_init(&b, rf_boot_by_button(r[i].reas), 6, 5);
        CHECK(rf_boot_key(&b, 6, true, 300) == r[i].button, "%s", r[i].what);
        CHECK(rf_boot_result(&b, 1300) == (r[i].button ? RF_BOOT_BLE : RF_BOOT_NONE), "%s", r[i].what);
        CHECK(rf_boot_result(&b, 1400) == RF_BOOT_NONE, "1 度だけ");
    }
#define START() rf_boot_init(&b, true, 6, 5)
    START();
    CHECK(rf_boot_key(&b, 5, true, 200) && rf_boot_result(&b, 1199) == RF_BOOT_NONE, "1 秒未満");
    CHECK(rf_boot_result(&b, 1200) == RF_BOOT_RF, "2.4GHz のキー");
    START();
    rf_boot_key(&b, 5, true, 200);
    rf_boot_key(&b, 5, false, 900);
    CHECK(rf_boot_result(&b, 1300) == RF_BOOT_NONE, "途中で離した");
    rf_boot_key(&b, 5, true, 1000);
    CHECK(rf_boot_result(&b, 2100) == RF_BOOT_NONE, "離した後の押し直し");
    START();
    rf_boot_key(&b, 7, true, 200);
    CHECK(!rf_boot_key(&b, 5, true, 210) && rf_boot_result(&b, 1300) == RF_BOOT_NONE, "先に別のキー");
    START();
    rf_boot_key(&b, 5, true, 200);
    rf_boot_key(&b, 6, true, 210);
    CHECK(rf_boot_result(&b, 1300) == RF_BOOT_NONE, "2 つとも押した");
    START();
    CHECK(!rf_boot_key(&b, 5, true, 2000) && rf_boot_result(&b, 3100) == RF_BOOT_NONE, "起動後に押した");
}

int test_ota(int *n_checks) {
#define RUN(t) (printf("%s\n", #t), t)
    RUN(test_sha());
    RUN(test_check_image());
    RUN(test_receive());
    RUN(test_receive_disorder());
    RUN(test_resume_and_abort());
    RUN(test_reject());
    RUN(test_digest());
    RUN(test_swap());
    RUN(test_boot_key());
    *n_checks = checks;
    return failures;
}

/* ---------- 無線の模擬実行(test_rf.c)から使う機器 ---------- */

void ota_sim_start(uint8_t side, uint32_t size, void (*send)(const void *, uint8_t), uint8_t hash[32]) {
    reset_dev(side);
    make_image(new_image, size, side);
    sha(new_image, size, hash);
    forward = send;
}
void ota_sim_record(const uint8_t *d, size_t n) { rf_ota_record(&dev, d, n); }
bool ota_sim_step(void) { return rf_ota_step(&dev); }
size_t ota_sim_chunk(uint8_t *b, uint32_t size, uint32_t index) { return chunk(b, new_image, size, index); }
bool ota_sim_same(uint32_t size) { return !memcmp(&flash[RF_OTA_STAGE], new_image, size); }
void ota_sim_end(void) { forward = NULL; }
