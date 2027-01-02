/*
 * M2R 無線プロトコルのホストテスト。
 *   1. 暗号の公開テストベクター
 *   2. キューの単体テスト
 *   3. PC の OS の推定と、右手での決め方
 *   4. 左・右・ドングルを、損失・衝突・電源断のある無線路でつないだ模擬実行
 *      (送信時間、暗号処理、HFXO の起動は RF.md に書いた見積もり値を使う)
 */
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "rf_host.h"
#include "rf_order.h"
#include "rf_ota.h"
#include "rf_prx.h"
#include "rf_ptx.h"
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

/* ---------- 乱数 ---------- */

static uint64_t seed = 88172645463325252ull;
static uint32_t rnd(void) {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    return (uint32_t)(seed >> 16);
}
bool rf_random(uint8_t *out, size_t len) {
    for (size_t i = 0; i < len; i++) {
        out[i] = (uint8_t)rnd();
    }
    return true;
}

static void hex(const char *s, uint8_t *out) {
    for (unsigned v; *s && sscanf(s, "%2x", &v) == 1; s += 2) {
        *out++ = (uint8_t)v;
    }
}

/* ---------- 1. 暗号 ---------- */

static void test_crypto(void) {
    uint8_t k[16], in[64], out[64], want[64], mic[8], nonce[13], aad[8];

    hex("000102030405060708090a0b0c0d0e0f", k);
    hex("00112233445566778899aabbccddeeff", in);
    hex("69c4e0d86a7b0430d8cdb78070b4c55a", want);
    rf_aes128(k, in, out);
    CHECK(!memcmp(out, want, 16), "FIPS-197 C.1");

    hex("2b7e151628aed2a6abf7158809cf4f3c", k);
    hex("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51"
        "30c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710",
        in);
    static const struct {
        int len;
        const char *mac;
    } cm[] = {{0, "bb1d6929e95937287fa37d129b756746"},
              {16, "070a16b46b4d4144f79bdd9dd04a287c"},
              {40, "dfa66747de9ae63030ca32611497c827"},
              {64, "51f0bebf7e3b9d92fc49741779363cfe"}};
    for (int i = 0; i < 4; i++) {
        rf_cmac(k, in, (size_t)cm[i].len, out);
        hex(cm[i].mac, want);
        CHECK(!memcmp(out, want, 16), "RFC 4493 長さ %d", cm[i].len);
    }

    /* RFC 3610 Packet Vector #1 */
    hex("C0C1C2C3C4C5C6C7C8C9CACBCCCDCECF", k);
    hex("00000003020100A0A1A2A3A4A5", nonce);
    hex("0001020304050607", aad);
    hex("08090A0B0C0D0E0F101112131415161718191A1B1C1D1E", in);
    hex("588C979A61C663D2F066D0C2C0F989806D5F6B61DAC384", want);
    rf_ccm_seal(k, nonce, aad, 8, in, 23, out, mic);
    CHECK(!memcmp(out, want, 23), "RFC 3610 #1 暗号文");
    hex("17E8D12CFDF926E0", want);
    CHECK(!memcmp(mic, want, 8), "RFC 3610 #1 MIC");
    uint8_t back[64];
    CHECK(rf_ccm_open(k, nonce, aad, 8, out, 23, back, mic) && !memcmp(back, in, 23), "復号");
    for (int bit = 0; bit < 23 * 8; bit++) {
        out[bit / 8] ^= (uint8_t)(1 << (bit % 8));
        CHECK(!rf_ccm_open(k, nonce, aad, 8, out, 23, back, mic), "改ざん検出 %d", bit);
        out[bit / 8] ^= (uint8_t)(1 << (bit % 8));
    }
    aad[0] ^= 1;
    CHECK(!rf_ccm_open(k, nonce, aad, 8, out, 23, back, mic), "ヘッダーの改ざん検出");
}

/* ---------- 2. キュー ---------- */

static void test_queue(void) {
    static struct rf_queue q;
    struct rf_rec rec;
    uint8_t buf[RF_BATCH_MAX];

    /* 満杯でも最後の状態が残る */
    rf_queue_reset(&q);
    for (int i = 0; i < 100; i++) {
        uint8_t keys = (uint8_t)i;
        rf_queue_push(&q, RF_REC_KEYS, &keys, 1, 0, 0);
    }
    CHECK(q.count == RF_QUEUE_LEN && rf_queue_at(&q, q.count - 1)->data[0] == 99, "最後の状態");

    /* マウス移動は、合算・あふれ・受領待ちの間でも総量が変わらない */
    rf_queue_reset(&q);
    long sum = 0, got = 0;
    for (int i = 0; i < 5000; i++) {
        struct rf_mouse m = {.buttons = (uint8_t)((rnd() % 50) == 0),
                             .d = {(int16_t)(rnd() % 200 - 90)}};
        sum += m.d[0];
        rf_queue_push(&q, RF_REC_MOUSE, &m, sizeof(m), i, 0);
        CHECK(q.count <= RF_QUEUE_LEN, "件数");
        if (rnd() % 40 == 0) {
            size_t n = rf_queue_encode(&q, buf, sizeof(buf), i);
            size_t n2 = rf_queue_encode(&q, buf, sizeof(buf), i);
            CHECK(n == n2, "再送しても同じ範囲");
            const uint8_t *b = buf;
            for (int c; (c = rf_rec_decode(b, n, &rec)) > 0; b += c, n -= (size_t)c) {
                struct rf_mouse r;
                memcpy(&r, rec.data, sizeof(r));
                got += r.d[0];
            }
            rf_queue_pop(&q, q.inflight);
        }
    }
    while (q.count) {
        struct rf_mouse r;
        memcpy(&r, rf_queue_at(&q, 0)->data, sizeof(r));
        got += r.d[0];
        rf_queue_pop(&q, 1);
    }
    CHECK(sum == got, "移動量 %ld != %ld", sum, got);

    /* 桁あふれする合算は別のレコードに分ける */
    rf_queue_reset(&q);
    struct rf_mouse big = {.d = {30000}};
    rf_queue_push(&q, RF_REC_MOUSE, &big, sizeof(big), 0, 0);
    rf_queue_push(&q, RF_REC_MOUSE, &big, sizeof(big), 0, 0);
    CHECK(q.count == 2, "桁あふれ");

    /* エンコーダーは同じセンサーの分だけを合算する */
    rf_queue_reset(&q);
    struct rf_sensor turn = {.index = 0, .channel = 3, .v = {18, 0}};
    for (int i = 0; i < 5; i++) {
        rf_queue_push(&q, RF_REC_SENSOR, &turn, sizeof(turn), 0, 0);
    }
    struct rf_sensor total;
    memcpy(&total, rf_queue_at(&q, 0)->data, sizeof(total));
    CHECK(q.count == 1 && total.v[0] == 90, "エンコーダーの合算 %d", (int)total.v[0]);

    /* 壊れた入力 */
    uint8_t bad[] = {RF_REC_KBD, 200, 0, 0, 1};
    CHECK(rf_rec_decode(bad, sizeof(bad), &rec) == -1, "長さが不正");
    CHECK(rf_rec_decode(bad, 2, &rec) == -1, "途中で終わる");
}

/* ---------- 3. 模擬実行 ---------- */

#define STEP 10
#define T_PREP 150    /* 暗号化と割り込みの処理 */
#define T_RAMP 45     /* 送受信の立ち上がり(高速モード 40us) */
#define T_TURN 300    /* 受信完了から返信開始まで(復号 + 暗号化) */
#define T_TIMEOUT 700 /* 送信完了から返信の先頭を待つ時間 */
#define T_HFXO 400
#define HF_KEEP 5000
#define T_SCAN 60 /* ドングルが ACK の後で他のチャネルの雑音を測る間、受信できない時間 */

/* ---------- 3. PC の OS ---------- */

struct seq {
    const char *name;
    uint8_t os;
    uint16_t len[20]; /* 0 で終わる */
};
/* QMK の quantum/os_detection/tests/os_detection.cpp に記録されている、実機で集めた要求の並び。
 * OS は M2R での扱い(Windows と macOS 以外は「不明」) */
static const struct seq SEQS[] = {
#define A 0xFF
#define L 0x20A
    {"Windows 10 (ChibiOS)", 1, {A, A, 4, 0x24, 4, 0x24, 4, A, 0x24, A, 4, A, 0x24, 4, 0x24, L, L, L}},
    {"Windows 10 別の PC (ChibiOS)", 1, {A, A, 4, 0x24, 4, 0x24, 4, 0x24, 4, 0x24, 4, 0x24}},
    {"Windows 10 初回 (LUFA)", 1, {0x12, A, A, 4, 0x10, A, A, A, 4, 0x10, L, L, L, L, L, L}},
    {"Windows 10 2 回目以降 (LUFA)", 1, {A, A, 4, 0x10, A, 4, A, 0x10, A, L, L, L, L, L, L}},
    {"Windows 10 別の PC (LUFA)", 1, {A, A, 4, 0x10, 4, 0x10}},
    {"Windows 10 (V-USB)", 1, {A, A, 4, 0xE, A}},
    {"Windows 10 別の PC (V-USB)", 1, {A, A, 4, 0xE, 4}},
    {"Windows 11 (M2R のドングル、書き込み直後)", 1,
     {A, A, A, 0x202, 0x202, 0x202, 0x202, 0x402, 0x402, A, 0x402, A, 0x402, A, 0x402, A, 0x402, A}},
    {"Windows 11 (M2R のドングル、挿し直し)", 1,
     {A, A, A, A, A, A, A, 0x402, A, 0x402, A, 0x402, A, 0x202, 0x402, A, 0x202, 0x402}},
    {"macOS 12.5", 2, {2, 0x24, 2, 0x28, A}},
    {"macOS M1", 2, {2, 0x32, 2, 0x24, 0x101, A}},
    {"macOS 15.1", 2, {2, 0x4E, 2, 0x1C, 2, 0x1A, A, A}},
    {"macOS 15 別の PC", 2, {2, 0x0E, 2, 0x1E, 2, 0x42, A}},
    {"macOS 15 繰り返し", 2, {2, 0x42, 2, 0x1C, 2, 0x1A, A, 2, 0x42, 2, 0x1C, 2, 0x1A, A}},
    {"macOS 26", 2, {2, 0x22, 2, 0x0E, 2, 0x42, A, A, 4, A}},
    {"macOS (LUFA)", 2, {2, 0x10, 2, 0xE, A}},
    {"macOS 15 (LUFA)", 2, {2, 0x64, 2, 0x28, A, A}},
    {"macOS (V-USB)", 2, {2, 0xE, 2, 0xE, A}},
    {"iOS (ChibiOS)", 0, {2, 0x24, 2, 0x28}},
    {"iOS (V-USB)", 0, {2, 0xE, 2, 0xE}},
    {"Linux", 0, {A, A, A}},
    {"Linux 別の PC", 0, {A, A, A, A, A, A}},
    {"PS5 (ChibiOS)", 0, {2, 4, 2, 0x28, 2, 0x24}},
    {"PS5 (V-USB)", 0, {2, 4, 2, 0xE, 2}},
    {"Nintendo Switch", 0, {0x82, A, 0x40, 0x40, A, 0x40, 0x40, A, 0x40, 0x40}},
    {"Quest 2", 0, {A, A, A, 0xFE, A, 0xFE, A, 0xFE, A, 0xFE, A}},
    {"途中まで", 0, {0x12, A, A}},
    {"macOS の途中まで", 0, {2, 0x24, A}},
    {"要求なし", 0, {0}},
#undef A
#undef L
};

static void test_host_guess(void) {
    for (size_t i = 0; i < sizeof(SEQS) / sizeof(SEQS[0]); i++) {
        size_t n = 0;
        while (n < 20 && SEQS[i].len[n]) {
            n++;
        }
        uint8_t os = rf_host_guess(SEQS[i].len, n);
        CHECK(os == SEQS[i].os, "%s: %d", SEQS[i].name, os);
    }
}

static void test_host_probe(void) {
    static const uint16_t win[] = {0xFF, 0xFF, 4, 0x16}, mac[] = {2, 0x16, 2, 8, 2, 0x22};
    struct rf_host_probe p = {.epoch = UINT16_MAX};
    int64_t t = 1000000;

    rf_host_reset(&p);
    CHECK(p.epoch == 1, "番号 0 は飛ばす");
    CHECK(!rf_host_poll(&p, true, t + 9000000) && p.judged == 0, "要求がなければ判定しない");
    for (int i = 0; i < 4; i++) {
        rf_host_request(&p, win[i], t += 1000);
        CHECK(!rf_host_poll(&p, true, t), "落ち着くまで待つ");
    }
    CHECK(!rf_host_poll(&p, false, t + RF_HOST_QUIET_US), "SET_CONFIGURATION まで待つ");
    CHECK(rf_host_poll(&p, true, t + RF_HOST_QUIET_US) && p.os == RF_OS_WINDOWS, "Windows");
    /* 後からアプリが文字列を読んでも変えない */
    for (int i = 0; i < 300; i++) {
        rf_host_request(&p, 2, t += 1000000);
        CHECK(!rf_host_poll(&p, true, t + RF_HOST_QUIET_US) && p.os == RF_OS_WINDOWS, "確定後");
    }
    CHECK(p.count == UINT8_MAX, "数は一回りしない");

    /* 途中で間が空いても、続きが来たら判定し直す */
    rf_host_reset(&p);
    CHECK(p.epoch == 2 && p.os == 0 && p.count == 0, "リセットで消える");
    for (int i = 0; i < 6; i++) {
        rf_host_request(&p, mac[i], t += 1000);
    }
    t += RF_HOST_QUIET_US;
    CHECK(!rf_host_poll(&p, true, t) && p.judged == 6 && p.os == 0, "iOS と区別できない間は不明");
    rf_host_request(&p, 0xFF, t += 1000);
    CHECK(rf_host_poll(&p, true, t + RF_HOST_QUIET_US) && p.os == RF_OS_MACOS, "macOS");
}

static void test_host_os(void) {
    struct rf_host_os h = {0};

    CHECK(rf_host_os_value(&h) == RF_OS_UNKNOWN, "一度も判定していない");
    /* Windows の PC。推定、Console の通知の順に届く */
    CHECK(!rf_host_os_report(&h, 10, 0), "列挙中");
    CHECK(rf_host_os_report(&h, 10, 1) && rf_host_os_value(&h) == 1, "推定");
    CHECK(!rf_host_os_notify(&h, 1), "同じ値なら保存しない");
    /* 通知は推定より優先し、無線の再接続で同じ内容が届いても変わらない */
    CHECK(!rf_host_os_report(&h, 10, 2) && rf_host_os_value(&h) == 1 && h.notified == 1, "通知を優先");

    /* スリープ復帰: 列挙し直す間も、推定が不明でも値は揺れない */
    CHECK(!rf_host_os_report(&h, 11, 0) && rf_host_os_value(&h) == 1 && !h.notified, "列挙し直し");
    CHECK(!rf_host_os_report(&h, 11, 1) && rf_host_os_value(&h) == 1, "同じ PC");

    /* Console の通知の後に Mac へ挿し替え。推定が決まったらすぐ切り替わる */
    rf_host_os_notify(&h, 1);
    CHECK(!rf_host_os_report(&h, 500, 0) && rf_host_os_value(&h) == 1, "確定するまでは前回の値");
    CHECK(rf_host_os_report(&h, 500, 2) && rf_host_os_value(&h) == 2, "前の PC の通知は使わない");
    CHECK(!rf_host_os_report(&h, 501, 0) && rf_host_os_value(&h) == 2, "不明なら前回の値");

    /* 手動設定は最優先で、前回の値には残さない */
    h.manual = 1;
    CHECK(rf_host_os_value(&h) == 1 && h.last == 2, "手動設定");
    CHECK(!rf_host_os_notify(&h, 2) && rf_host_os_value(&h) == 1, "通知より手動設定");
    h.manual = 0;
    CHECK(rf_host_os_value(&h) == 2, "自動に戻す");

    /* 推定を送らない古いドングル: Console の通知だけで動く */
    struct rf_host_os old = {.last = 2};
    CHECK(rf_host_os_value(&old) == 2 && rf_host_os_notify(&old, 1) && rf_host_os_value(&old) == 1,
          "古いドングル");
}

static int64_t air(size_t len) { return (int64_t)(2 + 4 + len + 3) * 4; } /* 2Mbps */

enum phase { IDLE, PREP, TX, WAIT, RX, SCAN };

struct node {
    struct rf_ptx p;
    enum phase ph;
    int64_t until, last_end;
    uint8_t f[RF_FRAME_MAX], reply[RF_FRAME_MAX];
    size_t len;
    uint8_t pipe, chan;
    bool on, hf, bad;
    int64_t tx_time, rx_time;
};

struct sim {
    int64_t now;
    struct node n[3]; /* RF_LEFT, RF_RIGHT */
    struct rf_prx d;
    enum phase dph;
    int64_t duntil;
    int dsrc;
    bool don;
    uint8_t dchan, dbuf[RF_FRAME_MAX];
    size_t dlen;
    double loss[RF_CHANNELS];
    /* 外部の干渉。busy は電波が出ている時間の割合で、ドングルの雑音の測定にも表れる。burst が 0 なら
     * フレームごとに独立に、0 でなければ平均 burst us の塊で出る。干渉の間に失う割合は局ごとに違う
     * (受信電力の余裕が左右で違う)。sloss はその局の DATA と ACK の両方に掛かる */
    double busy[RF_CHANNELS], sloss[3][RF_CHANNELS];
    int64_t burst[RF_CHANNELS], toggle[RF_CHANNELS];
    bool on[RF_CHANNELS];
    int64_t on_chan[RF_CHANNELS]; /* ドングルが各チャネルで待ち受けた時間 */
    int drops[3], left_drops; /* 左右が切断と判断した回数 / ドングルが左の切断を右へ伝えた回数 */
    int scans;
    /* 上位層 */
    uint8_t left_phys[6], right_view[6], pc[8];
    int left_edges, pc_edges;
    int right_batt, left_link;
    int64_t edge_t, lat_sum, lat_max;
    /* 左の打鍵ごとの時刻と、その時点の左の物理状態。PC の状態が一致したら、そこまでが届いた */
    struct {
        int64_t t;
        uint8_t keys[6];
    } pend[64];
    int npend;
    int lat_n, right_down_n, links[3], mode_at_left, mode_ack;
    long mouse_in, mouse_out;
    bool room;
    int64_t down_at[3];
    int pair_done;
    uint8_t dongle_net[16];
    bool pair_calc_p, pair_calc_d;
    int64_t pair_t;
    uint8_t cap[4000][RF_FRAME_MAX], cap_pipe[4000];
    int ncap;
} S;

static const uint8_t NET[16] = {9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 11, 12, 13, 14, 15, 16};
static const uint8_t PUB_P[RF_PUB_LEN] = {1}, PUB_D[RF_PUB_LEN] = {2};

static void push_left(void) {
    rf_ptx_push(&S.n[RF_LEFT].p, RF_REC_KEYS, S.left_phys, 6, S.now);
}

static void send_kbd(void) {
    uint8_t k[8] = {0};
    memcpy(k, S.right_view, 6);
    rf_ptx_push(&S.n[RF_RIGHT].p, RF_REC_KBD, k, 8, S.now);
}

static void cb_link(void *ctx, bool up) {
    int st = (int)(intptr_t)ctx;
    S.links[st] += up;
    if (!up) {
        S.down_at[st] = S.now;
        S.drops[st]++;
    }
    if (st == RF_LEFT && up) {
        push_left();
    }
    if (st == RF_RIGHT) {
        if (!up) { /* 右は左のキーをすべて離す */
            memset(S.right_view, 0, 6);
        } else {
            send_kbd();
        }
    }
}
static int live_replies;
static int cmd_n; /* 左が受け取った、右からの指示の数 */
static int ota_side; /* 更新を受けている局。0 なら更新していない */
static uint8_t ota_q[16][RF_REC_MAX], ota_len[16];
static int ota_n, ota_lost;
static struct rf_ota_state ota_state;
static int ota_reports;
static struct rf_host host_seen;
static int host_n;
static void cb_record(void *ctx, const struct rf_rec *r) {
    int st = (int)(intptr_t)ctx;
    if (r->type == RF_REC_OTA) { /* 実機では K_MSGQ で更新用のスレッドに渡す。あふれた分は捨てる */
        CHECK(st == ota_side, "更新のレコードは指定した側にだけ届く");
        if (ota_n < 16) {
            memcpy(ota_q[ota_n], r->data, r->len);
            ota_len[ota_n++] = r->len;
        } else {
            ota_lost++;
        }
    }
    if (r->type == RF_REC_CMD) {
        cmd_n++;
    }
    if (r->type == RF_REC_LIVE) {
        CHECK(st == RF_RIGHT, "Console request goes only to right");
        rf_ptx_push(&S.n[st].p, RF_REC_LIVE, r->data, r->len, S.now);
    }
    if (r->type == RF_REC_HOST) {
        CHECK(st == RF_RIGHT && r->len == sizeof(host_seen), "OS の推定は右にだけ届く");
        memcpy(&host_seen, r->data, sizeof(host_seen));
        host_n++;
    }
    if (st == RF_RIGHT && r->type == RF_REC_KEYS) {
        memcpy(S.right_view, r->data, 6);
        send_kbd();
    }
    if (st == RF_RIGHT && r->type == RF_REC_LEFT_LINK) {
        S.left_drops += S.left_link && !r->data[0];
        S.left_link = r->data[0];
        if (!r->data[0]) {
            memset(S.right_view, 0, 6);
            send_kbd();
        }
    }
    if (st == RF_RIGHT && r->type == RF_REC_BATTERY) {
        S.right_batt = r->data[0];
    }
    if (st == RF_RIGHT && r->type == RF_REC_MODE_BLE) {
        S.mode_ack++;
    }
    if (st == RF_LEFT && r->type == RF_REC_MODE_BLE) {
        S.mode_at_left++;
        rf_ptx_push(&S.n[RF_LEFT].p, RF_REC_MODE_BLE, NULL, 0, S.now);
    }
}
static void cb_usb(void *ctx, bool r) { (void)ctx, (void)r; }
static void cb_peer_p(void *ctx, const uint8_t *pub) {
    (void)ctx;
    CHECK(!memcmp(pub, PUB_D, RF_PUB_LEN), "ドングルの公開鍵");
    S.pair_calc_p = true;
    S.pair_t = S.now + 200000;
}
static void cb_done_p(void *ctx) { (void)ctx, S.pair_done++; }
static const struct rf_ptx_cb PCB = {cb_link, cb_record, cb_usb, cb_peer_p, cb_done_p};

static bool d_room(void *c) { return (void)c, S.room; }
static void lat_add(int64_t l) {
    S.lat_sum += l;
    S.lat_n++;
    S.lat_max = l > S.lat_max ? l : S.lat_max;
}
static void d_record(void *c, const struct rf_rec *r) {
    (void)c;
    if (r->type == RF_REC_LIVE) {
        CHECK(r->len == RF_REC_MAX && r->data[0] == live_replies && r->data[RF_REC_MAX - 1] == 42,
              "Console reply %d", live_replies);
        live_replies++;
    }
    if (r->type == RF_REC_KBD) {
        if (memcmp(S.pc, r->data, 8)) {
            S.pc_edges++;
            int j = -1;
            for (int i = 0; i < S.npend; i++) {
                j = memcmp(S.pend[i].keys, r->data, 6) ? j : i;
            }
            for (int i = 0; i <= j; i++) {
                lat_add(S.now - S.pend[i].t);
            }
            if (j >= 0) {
                S.npend -= j + 1;
                memmove(S.pend, &S.pend[j + 1], sizeof(S.pend[0]) * (size_t)S.npend);
            } else if (S.edge_t) {
                lat_add(S.now - S.edge_t);
            }
            S.edge_t = 0;
        }
        memcpy(S.pc, r->data, 8);
    }
    if (r->type == RF_REC_MOUSE) {
        struct rf_mouse m;
        memcpy(&m, r->data, sizeof(m));
        S.mouse_out += m.d[0];
    }
}
static void d_down(void *c) {
    (void)c;
    S.right_down_n++;
    memset(S.pc, 0, 8);
}
static void d_peer(void *c, const uint8_t *pub) {
    (void)c;
    CHECK(!memcmp(pub, PUB_P, RF_PUB_LEN), "右の公開鍵");
    S.pair_calc_d = true;
}
static void d_done(void *c, const uint8_t *k) { (void)c, memcpy(S.dongle_net, k, 16); }
static void d_ota(void *c, uint8_t st, const struct rf_rec *r) {
    (void)c;
    CHECK(st == ota_side && r->len == sizeof(ota_state), "更新の状態");
    memcpy(&ota_state, r->data, sizeof(ota_state));
    ota_reports++;
}
static const struct rf_prx_cb DCB = {d_room, d_record, d_down, d_peer, d_done, d_ota};

static void dongle_boot(bool net) {
    rf_prx_init(&S.d, &DCB, NULL);
    S.d.usb_ready = true;
    if (net) {
        rf_prx_set_net(&S.d, NET);
    }
    S.dph = IDLE;
    S.don = true;
    memset(S.pc, 0, 8);
}

static void boot(int st) {
    struct node *n = &S.n[st];
    memset(n, 0, sizeof(*n));
    rf_ptx_init(&n->p, (uint8_t)st, &PCB, (void *)(intptr_t)st, rnd());
    rf_ptx_start(&n->p, NET, S.now);
    n->on = true;
}

static void sim_init(double loss) {
    memset(&S, 0, sizeof(S));
    S.now = 1000000;
    S.room = true;
    for (int i = 0; i < RF_CHANNELS; i++) {
        S.loss[i] = loss;
    }
    dongle_boot(true);
    boot(RF_LEFT);
    boot(RF_RIGHT);
}

static bool lost(uint8_t ch) { return (rnd() % 10000) < S.loss[ch] * 10000; }
static bool interfered(uint8_t ch) {
    if (S.burst[ch]) {
        return S.on[ch];
    }
    return S.busy[ch] > 0 && (rnd() % 10000) < S.busy[ch] * 10000;
}
static bool lost_by(int st, uint8_t ch) {
    bool l = lost(ch);
    return (S.sloss[st][ch] > 0 && interfered(ch) && (rnd() % 10000) < S.sloss[st][ch] * 10000) || l;
}

/* 塊で出る干渉の、次に出る(止む)時刻。長さは平均の 0〜2 倍で一様にばらつかせる */
static void interfere_step(void) {
    for (int c = 0; c < RF_CHANNELS; c++) {
        if (S.burst[c] && S.now >= S.toggle[c]) {
            S.on[c] = !S.on[c] && S.busy[c] > 0;
            double mean = S.on[c] ? (double)S.burst[c] : S.burst[c] * (1 - S.busy[c]) / S.busy[c];
            S.toggle[c] = S.now + 1 + (int64_t)(mean * 2 * (rnd() % 1000) / 1000);
        }
    }
}

/* RSSI の 1 回の測定値(dBm)。外部の電波が出ていれば強く、なければ熱雑音の近くになる */
static int noise_sample(uint8_t ch) {
    return interfered(ch) ? -50 - (int)(rnd() % 15) : -97 + (int)(rnd() % 5) - 2;
}

static void step_ptx(int st) {
    struct node *n = &S.n[st];
    if (!n->on) {
        if (S.dph == RX && S.dsrc == st) {
            S.dph = IDLE; /* 送信の途中で電源が切れた。ドングルは CRC の誤りとして受信し直す */
        }
        return;
    }
    switch (n->ph) {
    case IDLE: {
        int64_t t = rf_ptx_next(&n->p, S.now);
        if (t <= S.now) {
            bool cold = S.now - n->last_end > HF_KEEP;
            n->ph = PREP;
            n->until = S.now + (cold ? T_HFXO : 0) + T_PREP;
        }
        break;
    }
    case PREP:
        if (S.now >= n->until) {
            n->len = rf_ptx_build(&n->p, S.now, n->f);
            if (!n->len) {
                n->ph = IDLE;
                break;
            }
            CHECK(n->len <= RF_FRAME_MAX && n->len == (size_t)n->f[1] + 2, "長さ");
            n->chan = n->p.chan;
            n->pipe = rf_ptx_station(&n->p);
            n->ph = TX;
            n->bad = lost_by(st, n->chan);
            n->until = S.now + T_RAMP + air(n->len);
            n->tx_time += T_RAMP + air(n->len);
            if (S.ncap < 4000) {
                memcpy(S.cap[S.ncap], n->f, RF_FRAME_MAX);
                S.cap_pipe[S.ncap++] = n->pipe;
            }
            if (S.don && S.dph == IDLE && S.dchan == n->chan) {
                S.dph = RX;
                S.dsrc = st;
            } else {
                n->bad = true;
            }
            for (int o = 1; o < 3; o++) { /* 同じチャネルで重なれば両方失われる */
                if (o != st && S.n[o].ph == TX && S.n[o].chan == n->chan) {
                    S.n[o].bad = n->bad = true;
                }
            }
        }
        break;
    case TX:
        if (S.now >= n->until) {
            n->ph = WAIT;
            n->until = S.now + T_TIMEOUT;
            if (S.dph == RX && S.dsrc == st) {
                if (n->bad) {
                    S.dph = IDLE;
                } else {
                    S.dlen = rf_prx_frame(&S.d, S.now, n->pipe, n->f, S.dbuf);
                    S.dph = S.dlen ? PREP : IDLE;
                    S.duntil = S.now + T_TURN;
                }
            }
        }
        break;
    case WAIT:
        if (S.now >= n->until) {
            n->ph = IDLE;
            n->last_end = S.now;
            n->rx_time += T_TIMEOUT;
            rf_ptx_result(&n->p, S.now, NULL);
        }
        break;
    case RX:
    case SCAN:
        break;
    }
}

static void step_dongle(void) {
    if (!S.don) {
        return;
    }
    if (S.dph == IDLE) {
        rf_prx_tick(&S.d, S.now);
        S.dchan = S.d.chan;
    } else if (S.dph == SCAN && S.now >= S.duntil) {
        S.dph = IDLE;
    } else if (S.dph == PREP && S.now >= S.duntil) {
        S.dph = TX;
        S.duntil = S.now + T_RAMP + air(S.dlen);
        if (S.n[S.dsrc].ph == WAIT) {
            S.n[S.dsrc].ph = RX;
        }
    } else if (S.dph == TX && S.now >= S.duntil) {
        struct node *n = &S.n[S.dsrc];
        S.dph = IDLE;
        /* ACK を送り終えた直後に、他のチャネルの雑音を測る(dongle/src/main.c の on_radio) */
        int c = rf_prx_scan(&S.d, S.now);
        if (c >= 0) {
            rf_prx_noise(&S.d, S.now, (uint8_t)c, noise_sample((uint8_t)c));
            S.dph = SCAN;
            S.duntil = S.now + T_SCAN;
            S.scans++;
        }
        if (n->ph == RX) {
            bool bad = lost_by(S.dsrc, n->chan);
            struct node *o = &S.n[3 - S.dsrc];
            bad |= o->on && o->ph == TX && o->chan == n->chan;
            n->ph = IDLE;
            n->last_end = S.now;
            n->rx_time += T_TURN + T_RAMP + air(S.dlen);
            rf_ptx_result(&n->p, S.now, bad ? NULL : S.dbuf);
        }
    }
}

static void dongle_off(void) {
    S.don = false;
    S.dph = IDLE;
    for (int i = 1; i < 3; i++) {
        if (S.n[i].ph == RX) {
            S.n[i].ph = WAIT;
            S.n[i].until = S.now;
        }
    }
}

static void run(int64_t us) {
    for (int64_t end = S.now + us; S.now < end; S.now += STEP) {
        if (S.don) {
            S.on_chan[S.d.chan] += STEP;
        }
        interfere_step();
        step_ptx(RF_LEFT);
        step_ptx(RF_RIGHT);
        step_dongle();
        if (S.pair_t && S.now >= S.pair_t) {
            uint8_t secret[32] = {7}, kek[16];
            S.pair_t = 0;
            rf_pair_kek(secret, PUB_P, PUB_D, kek);
            rf_ptx_pair_kek(&S.n[RF_RIGHT].p, kek);
            rf_prx_pair_kek(&S.d, kek);
        }
    }
}

static void key(int k, bool down) {
    uint8_t m = (uint8_t)(1 << (k % 8));
    S.left_phys[k / 8] = down ? S.left_phys[k / 8] | m : S.left_phys[k / 8] & ~m;
    S.n[RF_LEFT].p.held = memcmp(S.left_phys, (uint8_t[6]){0}, 6) != 0;
    S.left_edges++;
    push_left();
    if (S.npend == 64) { /* 届かないまま溜まった。古い分は遅延を数えない */
        memmove(S.pend, &S.pend[1], sizeof(S.pend[0]) * 63);
        S.npend--;
    }
    S.pend[S.npend].t = S.now;
    memcpy(S.pend[S.npend++].keys, S.left_phys, 6);
}

static void same_state(const char *what) {
    CHECK(!memcmp(S.pc, S.left_phys, 6), "%s: PC の状態が左の物理状態と違う", what);
}

static void test_typing(double loss, bool mouse) {
    sim_init(loss);
    run(500000);
    CHECK(S.links[1] >= 1 && S.links[2] >= 1, "接続 %d %d", S.links[1], S.links[2]);
    S.pc_edges = S.left_edges = 0;
    bool down[43] = {0};
    for (int i = 0; i < 1500; i++) {
        int k = (int)(rnd() % 43);
        down[k] = !down[k];
        key(k, down[k]);
        for (int j = 0; j < 4 && mouse; j++) {
            struct rf_mouse m = {.d = {(int16_t)(rnd() % 40)}};
            S.mouse_in += m.d[0];
            rf_ptx_push(&S.n[RF_RIGHT].p, RF_REC_MOUSE, &m, sizeof(m), S.now);
            run(8000);
        }
        run(15000 + rnd() % 30000);
    }
    run(300000);
    same_state("打鍵");
    CHECK(S.pc_edges == S.left_edges, "変化の回数 %d / %d", S.pc_edges, S.left_edges);
    CHECK(S.mouse_in == S.mouse_out, "移動量 %ld / %ld", S.mouse_in, S.mouse_out);
    CHECK(S.down_at[1] == 0 && S.down_at[2] == 0, "途中で切断");
    /* 左右の衝突と少しの損失は再送で足りるので、チャネルはほとんど変えない */
    CHECK(loss > 0 || S.d.n_hop == 0, "衝突だけでチャネルを変えた %u", S.d.n_hop);
    CHECK(loss > 0.1 || S.d.n_hop <= 3, "損失 %.0f%% でチャネルを変えた %u", loss * 100, S.d.n_hop);
    printf("  損失 %2.0f%% %s: 左の打鍵からドングルまで 平均 %.2fms 最大 %.2fms、再送 左 %u/%u 右 %u/%u、チャネル変更 %u\n",
           loss * 100, mouse ? "+ マウス" : "        ", (double)S.lat_sum / S.lat_n / 1000,
           (double)S.lat_max / 1000, S.n[1].p.n_fail, S.n[1].p.n_tx, S.n[2].p.n_fail,
           S.n[2].p.n_tx, S.d.n_hop);
}

/* 右のキーとマウスの遅延。キューへ積んでからドングルが受け取るまで */
static void test_right_latency(double loss) {
    sim_init(loss);
    run(500000);
    for (int i = 0; i < 2000; i++) {
        uint8_t k[8] = {0, 0, (uint8_t)(1 + i % 100)};
        S.edge_t = S.now;
        rf_ptx_push(&S.n[RF_RIGHT].p, RF_REC_KBD, k, 8, S.now);
        run(20000 + rnd() % 10000);
        CHECK(S.edge_t == 0 && !memcmp(S.pc, k, 8), "右のキーが届く");
    }
    printf("  右のキーからドングルまで(損失 %.0f%%) 平均 %.2fms 最大 %.2fms\n", loss * 100,
           (double)S.lat_sum / S.lat_n / 1000, (double)S.lat_max / 1000);
}

/* 無操作の長さごとに、最初の 1 打の遅延を測る */
static void test_first_key(int64_t idle, int rounds) {
    sim_init(0);
    run(500000);
    for (int i = 0; i < rounds; i++) {
        S.edge_t = 0;
        run(idle + rnd() % 40000);
        key(3, true);
        run(100000);
        same_state("最初の 1 打");
        S.edge_t = 0; /* 遅延は押下だけを数える */
        S.left_phys[0] = 0;
        S.n[RF_LEFT].p.held = false;
        push_left();
        run(100000);
    }
    printf("  無操作 %5.1f 秒のあとの最初の 1 打: 平均 %.2fms 最大 %.2fms\n", idle / 1e6,
           (double)S.lat_sum / S.lat_n / 1000, (double)S.lat_max / 1000);
}

static void test_dongle_restart(void) {
    int64_t worst = 0;
    for (int i = 0; i < 30; i++) {
        sim_init(0.02);
        run(400000 + rnd() % 50000);
        key(5, true);
        key(9, true);
        run(100000);
        same_state("押下");
        dongle_off();
        run(400000 + rnd() % 2000000);
        CHECK(S.right_view[0] == 0 && S.right_view[1] == 0, "ドングルが消えたら左のキーを離す");
        key(9, false); /* 切断中に離した */
        dongle_boot(true);
        int64_t t0 = S.now;
        while (memcmp(S.pc, S.left_phys, 6) && S.now - t0 < 5000000) {
            run(1000);
        }
        worst = S.now - t0 > worst ? S.now - t0 : worst;
        run(100000);
        same_state("ドングルの再起動後");
        CHECK(S.pc[1] == 0, "切断中に離したキーは戻らない");
    }
    CHECK(worst < 1000000, "復帰 %" PRId64 "us", worst);
    printf("  ドングルの再起動から状態の一致まで 最大 %.0fms\n", worst / 1000.0);

    /* 瞬断: 右がまだ切断と判断していない間に、ドングルだけが再起動する */
    for (int i = 0; i < 30; i++) {
        sim_init(0);
        run(500000);
        key(5, true);
        run(50000);
        dongle_off();
        run(20000 + rnd() % 200000);
        dongle_boot(true);
        run(1500000);
        same_state("瞬断後");
    }
}

static void test_dongle_absent(void) {
    sim_init(0);
    run(500000);
    int64_t t0 = S.now;
    dongle_off();
    run(500000);
    CHECK(S.down_at[2] > t0 && S.down_at[2] - t0 < 400000, "右の切断検知 %" PRId64,
          S.down_at[2] - t0);
    run(60000000);
    int64_t a = S.n[2].tx_time, b = S.n[2].rx_time;
    run(20000000);
    double duty = (double)(S.n[2].tx_time - a + S.n[2].rx_time - b) / 20000000;
    CHECK(duty < 0.01, "探索の無線使用率 %f", duty);
    a = S.n[2].tx_time + S.n[2].rx_time;
    for (int i = 0; i < 1000; i++) { /* 相手がいないまま操作し続ける */
        rf_ptx_activity(&S.n[2].p, S.now);
        run(8000);
    }
    double busy = (double)(S.n[2].tx_time + S.n[2].rx_time - a) / 8000000;
    CHECK(busy < 0.25, "操作中の探索 %f", busy);
    printf("  ドングルなし: 探索の無線使用率 無操作 %.2f%%、操作中 %.1f%%\n", duty * 100, busy * 100);
    dongle_boot(true);
    t0 = S.now;
    while (!S.n[2].p.up && S.now - t0 < 10000000) {
        run(1000);
    }
    CHECK(S.now - t0 < 2500000, "再接続 %" PRId64, S.now - t0);
}

static void test_jam(void) {
    int64_t worst = 0;
    for (int i = 0; i < 40; i++) {
        sim_init(0.01);
        run(500000 + rnd() % 100000);
        S.loss[S.d.chan] = 1.0; /* いまのチャネルが塞がれる */
        S.loss[(S.d.chan + 1) % RF_CHANNELS] = 1.0;
        key(7, true);
        int64_t t0 = S.now;
        while (memcmp(S.pc, S.left_phys, 6) && S.now - t0 < 3000000) {
            run(500);
        }
        worst = S.now - t0 > worst ? S.now - t0 : worst;
        run(200000);
        same_state("チャネル妨害");
        CHECK(S.down_at[2] == 0 && S.down_at[1] == 0, "切断せずに移る");
    }
    CHECK(worst < 300000, "妨害からの復帰 %" PRId64, worst);
    printf("  使用中と次のチャネルが塞がれたときの打鍵の遅延 最大 %.0fms\n", worst / 1000.0);

    sim_init(0.02); /* 40% 失われるチャネルからは離れる */
    run(500000);
    uint8_t c = S.d.chan;
    S.loss[c] = 0.4;
    run(5000000);
    CHECK(S.d.chan != c, "損失の多いチャネルから移る");
}

static void test_left_lost(void) {
    sim_init(0);
    run(500000);
    key(1, true);
    run(100000);
    same_state("押下");
    S.n[RF_LEFT].on = false; /* 押したまま電源が切れた */
    int64_t t0 = S.now;
    while (S.pc[0] && S.now - t0 < 3000000) {
        run(1000);
    }
    CHECK(S.now - t0 < 400000, "左の切断で全解放 %" PRId64, S.now - t0);
    CHECK(S.left_link == 0, "左の切断を右へ通知");
    printf("  キーを押したまま左が消えたとき、全解放まで %.0fms\n", (S.now - t0) / 1000.0);
    memset(S.left_phys, 0, 6);
    boot(RF_LEFT);
    run(1000000);
    CHECK(S.left_link == 1, "左の再接続");

    /* 左が無操作のとき、1 秒ごとの生存確認だけで切断とみなさない */
    int before = S.links[1];
    run(20000000);
    CHECK(S.left_link == 1 && S.links[1] == before, "無操作の左を切断しない");

    /* 右が押したまま消えたら、PC 側を全解放する */
    key(2, true);
    run(50000);
    S.n[RF_RIGHT].on = false;
    run(600000);
    CHECK(S.pc[0] == 0 && S.right_down_n >= 1, "右の切断で全解放");
}

static void test_busy(void) {
    sim_init(0.05);
    run(500000);
    for (int i = 0; i < 2000; i++) {
        struct rf_mouse m = {.d = {(int16_t)(rnd() % 100)}};
        S.mouse_in += m.d[0];
        rf_ptx_push(&S.n[2].p, RF_REC_MOUSE, &m, sizeof(m), S.now);
        S.room = (i / 50) % 2; /* PC が 0.2 秒ずつ受け取らない */
        run(4000);
    }
    S.room = true;
    run(300000);
    CHECK(S.mouse_in == S.mouse_out, "受け取れない間の移動量 %ld / %ld", S.mouse_in, S.mouse_out);
    CHECK(S.links[2] == 1, "受け取れなくても切断しない");
}

static void test_replay(void) {
    sim_init(0);
    run(500000);
    for (int i = 0; i < 20; i++) {
        key(i, true);
        run(20000);
    }
    for (int i = 0; i < 20; i++) {
        key(i, false);
        run(20000);
    }
    same_state("再送攻撃の前");
    int n = S.ncap, edges = S.pc_edges, l1 = S.links[1], l2 = S.links[2];
    uint8_t out[RF_FRAME_MAX];
    for (int i = 0; i < n; i++) { /* 傍受した全フレームをそのまま送り付ける */
        size_t r = rf_prx_frame(&S.d, S.now, S.cap_pipe[i], S.cap[i], out);
        CHECK(!(S.cap[i][0] == RF_F_DATA && r), "再送された DATA に応答しない");
    }
    CHECK(S.pc_edges == edges, "再送で入力が起きない");
    key(4, true);
    run(100000);
    same_state("再送攻撃の後も通信できる");
    CHECK(S.links[1] == l1 && S.links[2] == l2, "HELLO の再送でセッションが壊れない %d→%d %d→%d", l1,
          S.links[1], l2, S.links[2]);

    for (int i = 0; i < 20000; i++) { /* でたらめなフレーム */
        uint8_t f[RF_FRAME_MAX];
        rf_random(f, sizeof(f));
        f[0] = (uint8_t)(1 + rnd() % 8);
        f[1] = (uint8_t)(rnd() % (RF_FRAME_MAX - 1));
        CHECK(rf_prx_frame(&S.d, S.now, (uint8_t)(rnd() % 3), f, out) == 0, "偽のフレーム");
    }
    /* 別の鍵の機器は接続できない */
    uint8_t other[16] = {1};
    rf_ptx_start(&S.n[RF_LEFT].p, other, S.now);
    S.n[RF_LEFT].p.up = false;
    run(1000000);
    CHECK(!S.n[RF_LEFT].p.up, "鍵が違えばつながらない");
}

/* 同じ (鍵, 種別, カウンター) を 2 度使わないこと。再起動と再接続を繰り返して確かめる */
struct use {
    uint8_t key[16], type;
    uint32_t ctr;
};
static struct use used[40000];
static int nused;
static int cmp_use(const void *a, const void *b) { return memcmp(a, b, sizeof(struct use)); }

static void test_nonce(void) {
    nused = 0;
    memset(used, 0, sizeof(used));
    sim_init(0.3);
    for (int i = 0; i < 400; i++) {
        uint32_t tx[3], dtx[3];
        uint8_t k[3][16];
        for (int s = 1; s < 3; s++) {
            tx[s] = S.n[s].p.s.tx, dtx[s] = S.d.st[s].act.tx;
            memcpy(k[s], S.n[s].p.s.key, 16);
        }
        for (int t = 0; t < 1000; t++) {
            run(STEP);
            for (int s = 1; s < 3; s++) {
                struct rf_session *a = &S.n[s].p.s, *b = &S.d.st[s].act;
                if ((a->tx != tx[s] || memcmp(a->key, k[s], 16)) && a->tx && nused < 40000) {
                    memcpy(used[nused].key, a->key, 16);
                    used[nused].type = RF_F_DATA;
                    used[nused++].ctr = a->tx;
                }
                if (b->tx != dtx[s] && b->tx && nused < 40000) {
                    memcpy(used[nused].key, b->key, 16);
                    used[nused].type = RF_F_ACK;
                    used[nused++].ctr = b->tx;
                }
                tx[s] = a->tx, dtx[s] = b->tx;
                memcpy(k[s], a->key, 16);
            }
        }
        if (i % 40 == 20) {
            boot(1 + (int)(rnd() % 2));
        }
        if (i % 40 == 0 && S.dph == IDLE) {
            dongle_boot(true);
        }
    }
    qsort(used, (size_t)nused, sizeof(used[0]), cmp_use);
    int dup = 0;
    for (int i = 1; i < nused; i++) {
        dup += !memcmp(&used[i], &used[i - 1], sizeof(used[0]));
    }
    CHECK(nused > 1000 && dup == 0, "再利用 %d / %d", dup, nused);
}

static void test_live(void) {
    sim_init(0.1);
    run(500000);
    for (int i = 0; i < 8; i++) {
        uint8_t data[RF_REC_MAX] = {i, [RF_REC_MAX - 1] = 42};
        rf_queue_push(&S.d.st[RF_RIGHT].arq.q, RF_REC_LIVE, data, sizeof(data), S.now, 0);
    }
    run(1000000);
    CHECK(live_replies == 8, "Console round trip %d/8", live_replies);
}

static void test_host_relay(void) {
    sim_init(0.1);
    host_n = 0;
    rf_prx_host(&S.d, S.now, 7, 0); /* 右がいない間に決まった内容は、つながったときに届く */
    CHECK(S.d.st[RF_RIGHT].arq.q.count == 0, "右がいなければ積まない");
    run(500000);
    CHECK(host_n > 0 && host_seen.epoch == 7 && host_seen.os == 0, "接続時に届く");
    host_n = 0;
    run(2000000);
    CHECK(host_n == 0, "変わらない間は送らない %d", host_n);
    rf_prx_host(&S.d, S.now, 7, RF_OS_MACOS);
    run(100000);
    CHECK(host_n == 1 && host_seen.os == RF_OS_MACOS, "変わったら届く %d", host_n);

    /* 右だけが短時間で再起動しても、もう一度届く */
    memset(&host_seen, 0, sizeof(host_seen));
    boot(RF_RIGHT);
    run(500000);
    CHECK(host_seen.epoch == 7 && host_seen.os == RF_OS_MACOS, "右の再起動後に届く");

    /* 推定を送らないドングルでは届かない */
    sim_init(0);
    host_n = 0;
    run(500000);
    CHECK(host_n == 0, "番号がなければ送らない");
}

static void test_mode(void) {
    sim_init(0.1);
    run(500000);
    rf_ptx_push(&S.n[2].p, RF_REC_MODE_BLE, NULL, 0, S.now);
    int64_t t0 = S.now;
    while (!S.mode_ack && S.now - t0 < 3000000) {
        run(1000);
    }
    CHECK(S.mode_at_left == 1 && S.mode_ack == 1, "左への指示と受領 %d %d", S.mode_at_left,
          S.mode_ack);
    CHECK(S.now - t0 < 1500000, "無操作の左でも生存確認の間隔で届く");

    /* 左がいない間に右が BLE へ戻った場合、左がつながった時点で伝える */
    sim_init(0);
    run(500000);
    S.n[RF_LEFT].on = false;
    run(5000000);
    CHECK(S.left_link == 0, "左なし");
    rf_ptx_push(&S.n[2].p, RF_REC_MODE_BLE, NULL, 0, S.now);
    run(100000);
    S.n[RF_RIGHT].on = false;
    run(5000000);
    boot(RF_LEFT);
    run(500000);
    CHECK(S.mode_at_left == 1, "後から起動した左にも BLE への指示が届く");

    /* 右が ESB で起動し直したら、古い指示は取り消す */
    S.n[RF_LEFT].on = false;
    S.d.mode_pending = true;
    run(1000000);
    boot(RF_RIGHT);
    run(500000);
    boot(RF_LEFT);
    run(500000);
    CHECK(S.mode_at_left == 1, "取り消し済みの指示は届かない");
}

/* 左が「右がドングルにいるか」を正しく知る(左の追従の判断に使う) */
static void test_peer(double loss) {
    sim_init(loss);
    run(3000000);
    CHECK(S.n[RF_LEFT].p.up && S.n[RF_LEFT].p.peer, "右がいる");
    uint8_t level = 77;
    CHECK(!S.d.right_battery_ok, "右の残量は未受信");
    rf_ptx_push(&S.n[RF_RIGHT].p, RF_REC_BATTERY, &level, 1, S.now);
    run(500000);
    CHECK(S.d.right_battery_ok && S.d.right_battery == 77 && S.d.left_battery != 77, "右の残量");
    S.n[RF_RIGHT].on = false;
    run(4000000);
    CHECK(S.n[RF_LEFT].p.up && !S.n[RF_LEFT].p.peer, "右がいない");
    boot(RF_RIGHT);
    run(4000000);
    CHECK(S.n[RF_LEFT].p.up && S.n[RF_LEFT].p.peer, "右が戻った");
    S.don = false;
    run(5000000);
    CHECK(!S.n[RF_LEFT].p.peer, "ドングルがなければ右もいない");
}

static void test_pairing(double loss) {
    sim_init(loss);
    dongle_boot(false);
    S.n[RF_LEFT].on = false;
    run(300000);
    CHECK(!S.n[2].p.up, "鍵のないドングルとはつながらない");
    while (S.n[2].ph != IDLE) {
        run(STEP);
    }
    rf_ptx_pair(&S.n[2].p, NET, PUB_P, S.now, 60000000, false);
    run(1000000);
    CHECK(!S.pair_done, "ドングルが受付中でなければ成立しない");
    rf_prx_pair_open(&S.d, PUB_D, S.now + 60000000);
    int64_t t0 = S.now;
    while (!S.n[2].p.up && S.now - t0 < 10000000) {
        run(1000);
    }
    CHECK(S.pair_done == 1 && S.n[2].p.up, "ペアリング");
    CHECK(!memcmp(S.dongle_net, NET, 16), "ネットワーク鍵が一致");
    for (int i = 0; i < S.ncap; i++) {
        for (int j = 0; j + 16 <= RF_FRAME_MAX; j++) {
            CHECK(memcmp(&S.cap[i][j], NET, 16) != 0, "鍵が平文で流れない");
        }
    }
    run(4000000);
    CHECK(!S.d.pairing, "受付を閉じる");
    printf("  ペアリングから接続まで %.0fms(損失 %.0f%%、鍵の計算 200ms と仮定)\n",
           (S.now - 4000000 - t0) / 1000.0, loss * 100);
}

/* ---------- 複数のドングル ---------- */

static void switch_all(const uint8_t key[16]) {
    for (int st = RF_LEFT; st <= RF_RIGHT; st++) {
        while (S.n[st].ph != IDLE) {
            run(STEP);
        }
        rf_ptx_switch(&S.n[st].p, key, S.now);
    }
}

static void test_slots(double loss) {
    uint8_t keys[RF_SLOTS][16];

    for (uint8_t i = 0; i < RF_SLOTS; i++) {
        rf_slot_key(NET, i, keys[i]);
        for (uint8_t j = 0; j < i; j++) {
            CHECK(memcmp(keys[i], keys[j], 16), "番号ごとに鍵が違う %d %d", i, j);
            CHECK(rf_key_id(keys[i]) != rf_key_id(keys[j]), "番号ごとに識別子が違う %d %d", i, j);
        }
    }
    CHECK(!memcmp(keys[0], NET, 16), "0 番は元の鍵(1 台だけの頃のドングルがそのまま使える)");

    sim_init(loss);
    dongle_boot(true);
    run(1000000);
    CHECK(S.n[1].p.up && S.n[2].p.up, "0 番とつながる");

    /* 左のキーを押したまま 2 番へ移る。模擬のドングルは 1 台なので、鍵を替えて 2 番に見立てる */
    key(3, true);
    run(200000);
    switch_all(keys[2]);
    CHECK(!S.n[1].p.up && !S.n[2].p.up, "移るときは切断として扱う");
    int before = S.right_down_n;
    run(1000000);
    CHECK(!S.n[1].p.up && !S.n[2].p.up, "0 番のドングルとはつながらない");
    CHECK(S.right_down_n == before + 1, "前の PC では押したままのキーをすべて離す");
    rf_prx_set_net(&S.d, keys[2]);
    run(1500000);
    CHECK(S.n[1].p.up && S.n[2].p.up, "2 番とつながる");
    CHECK(S.d.net.id == rf_key_id(keys[2]), "ドングルの識別子が左右の計算と合う");
    CHECK(!memcmp(S.right_view, S.left_phys, 6), "押しているキーを送り直す");
    key(3, false);
    run(300000);
    CHECK(!memcmp(S.pc, (uint8_t[8]){0}, 8), "離した状態が PC に届く");
}

/* 左が指示を受けてほかのドングルへ移り、切断と判断される前に戻る。受領を返してから移れば、同じ指示は
 * 再び届かない(返さずに移ると届き、2 台の間を往復し続ける) */
static void test_slot_command(double loss, bool wait) {
    uint8_t other[16];

    rf_slot_key(NET, 1, other);
    sim_init(loss);
    dongle_boot(true);
    run(1000000);
    CHECK(S.n[1].p.up && S.n[2].p.up, "左右ともつながる");
    cmd_n = 0;
    rf_ptx_push(&S.n[RF_RIGHT].p, RF_REC_CMD, "2", 1, S.now);
    for (int64_t end = S.now + 3000000; !cmd_n && S.now < end;) {
        run(STEP);
    }
    CHECK(cmd_n == 1, "指示が左に届く");
    for (int64_t end = S.now + 200000; S.now < end && (wait && !rf_ptx_acked(&S.n[RF_LEFT].p));) {
        run(STEP);
    }
    while (S.n[RF_LEFT].ph != IDLE) {
        run(STEP);
    }
    rf_ptx_switch(&S.n[RF_LEFT].p, other, S.now);
    run(500000);
    while (S.n[RF_LEFT].ph != IDLE) {
        run(STEP);
    }
    rf_ptx_switch(&S.n[RF_LEFT].p, NET, S.now);
    run(2000000);
    CHECK(S.n[1].p.up, "左が戻る");
    CHECK(cmd_n == (wait ? 1 : 2), "同じ指示が届いた回数 %d", cmd_n);
}

/* ---------- 外部の干渉で、チャネルごとに損失が違う ---------- */


/* 左の物理キーをでたらめに押し離しし、右はトラックボールを動かし続ける */
static void type_for(int64_t us, bool mouse) {
    for (int64_t end = S.now + us; S.now < end;) {
        int k = (int)(rnd() % 43);
        key(k, !(S.left_phys[k / 8] & (1 << (k % 8))));
        if (mouse) {
            struct rf_mouse m = {.d = {(int16_t)(rnd() % 40)}};
            S.mouse_in += m.d[0];
            rf_ptx_push(&S.n[RF_RIGHT].p, RF_REC_MOUSE, &m, sizeof(m), S.now);
        }
        run(15000 + rnd() % 30000);
    }
}

static void reset_stats(void) {
    S.lat_sum = S.lat_max = 0;
    S.lat_n = S.npend = 0;
    memset(S.on_chan, 0, sizeof(S.on_chan));
    S.drops[RF_LEFT] = S.drops[RF_RIGHT] = S.left_drops = 0;
}

/* 干渉のあるチャネル(busy が大きい)で待ち受けた時間の割合 */
static double bad_share(void) {
    int64_t all = 0, bad = 0;
    for (int c = 0; c < RF_CHANNELS; c++) {
        all += S.on_chan[c];
        bad += S.busy[c] >= 0.2 ? S.on_chan[c] : 0;
    }
    return all ? (double)bad / all : 0;
}

static void print_span(const char *what) {
    printf("  %s: 左の打鍵から PC まで 平均 %.2fms 最大 %.2fms、干渉のあるチャネルにいた割合 %.0f%%、"
           "切断 左 %d 右 %d ドングルが左を切断 %d、損失によるチャネル変更 %u\n",
           what, S.lat_n ? (double)S.lat_sum / S.lat_n / 1000 : 0, (double)S.lat_max / 1000,
           bad_share() * 100, S.drops[RF_LEFT], S.drops[RF_RIGHT], S.left_drops, S.d.n_hop);
}

/* 実測(左が 4 つのチャネルで切れ、2414MHz では安定)に合わせ、8 チャネル中 4 つに、約 1ms の塊で
 * 出る干渉を置く(混んだ Wi-Fi など)。干渉の間、左はフレームを失い、受信電力に余裕のある右は 15% だけ
 * 失う。干渉は、つながった時点で使っているチャネルと、その次の 2 つ(順送りで移る先)に置く。
 * 修正前のコアでは、左の打鍵の遅延が平均 39ms・最大 452ms、切断 1 回(最初の 20 秒)になり、実測
 * (平均 25〜98ms、最大 194〜434ms、切断を繰り返す)に近い */
static void test_bad_channels(void) {
    static const uint8_t bad[4] = {0, 1, 2, 5};
    static const double duty[4] = {0.55, 0.45, 0.65, 0.55};

    sim_init(0);
    run(500000);
    CHECK(S.links[1] >= 1 && S.links[2] >= 1, "接続 %d %d", S.links[1], S.links[2]);
    for (int c = 0; c < RF_CHANNELS; c++) {
        S.busy[c] = 0.02;
    }
    for (int i = 0; i < 4; i++) {
        uint8_t c = (uint8_t)((S.d.chan + bad[i]) % RF_CHANNELS);
        S.busy[c] = duty[i];
        S.burst[c] = 1000;
        S.sloss[RF_LEFT][c] = 1;
        S.sloss[RF_RIGHT][c] = 0.15;
    }
    S.pc_edges = S.left_edges = 0;
    reset_stats();
    type_for(20000000, true);
    print_span("最初の 20 秒");
    int drops = S.drops[RF_LEFT] + S.drops[RF_RIGHT] + S.left_drops;
    reset_stats();
    type_for(40000000, true);
    run(300000);
    print_span("続く 40 秒  ");
    same_state("干渉のあるチャネルでの打鍵");
    CHECK(S.pc_edges == S.left_edges, "変化の回数 %d / %d", S.pc_edges, S.left_edges);
    CHECK(S.mouse_in == S.mouse_out, "移動量 %ld / %ld", S.mouse_in, S.mouse_out);
    CHECK(bad_share() < 0.05, "干渉のないチャネルへ移って留まる %.0f%%", bad_share() * 100);
    CHECK(drops == 0, "移るまでに切断しない %d", drops);
    CHECK(S.drops[RF_LEFT] + S.drops[RF_RIGHT] + S.left_drops == 0, "移った後に切断しない");
    CHECK(S.lat_max < 50000, "移った後の左の最大遅延 %.1fms", S.lat_max / 1000.0);
}

/* 使っているチャネルが悪くなるたびに移る。左だけが失う場合も移る。移るときに入力を落とさず、
 * 切断もしない(移ったことを知らせる ACK を逃した側も、ドングルを見つけ直す) */
static void test_hop_clean(void) {
    int moved = 0;
    int64_t worst = 0, total = 0;

    sim_init(0.01);
    for (int c = 0; c < RF_CHANNELS; c++) {
        S.busy[c] = 0.02;
    }
    run(500000);
    S.pc_edges = S.left_edges = 0;
    reset_stats();
    for (int i = 0; i < 12; i++) {
        uint8_t c = S.d.chan;
        int st = i % 3 == 2 ? RF_RIGHT : RF_LEFT;
        S.sloss[st][c] = 1; /* フレームの半分を失う */
        S.busy[c] = 0.5;
        int64_t t0 = S.now;
        while (S.d.chan == c && S.now - t0 < 10000000) {
            type_for(100000, true);
        }
        moved += S.d.chan != c;
        worst = S.now - t0 > worst ? S.now - t0 : worst;
        total += S.now - t0;
        type_for(2000000, true);
        S.sloss[st][c] = 0;
        S.busy[c] = 0.02;
    }
    run(300000);
    printf("  12 回の悪化: 左の打鍵から PC まで 平均 %.2fms 最大 %.2fms、切断 左 %d 右 %d "
           "ドングルが左を切断 %d、損失によるチャネル変更 %u\n",
           (double)S.lat_sum / S.lat_n / 1000, (double)S.lat_max / 1000, S.drops[RF_LEFT],
           S.drops[RF_RIGHT], S.left_drops, S.d.n_hop);
    printf("  悪くなってから移るまで 平均 %.1f 秒 最大 %.1f 秒(移れたのは %d / 12 回)\n", total / 12e6,
           worst / 1e6, moved);
    same_state("移った後");
    CHECK(moved == 12, "悪くなったチャネルから移る %d / 12", moved);
    CHECK(S.pc_edges == S.left_edges, "変化の回数 %d / %d", S.pc_edges, S.left_edges);
    CHECK(S.mouse_in == S.mouse_out, "移動量 %ld / %ld", S.mouse_in, S.mouse_out);
    CHECK(S.drops[RF_LEFT] + S.drops[RF_RIGHT] + S.left_drops == 0, "移るときに切断しない %d %d %d",
          S.drops[RF_LEFT], S.drops[RF_RIGHT], S.left_drops);
    CHECK(S.lat_max < 250000, "左の最大遅延 %.1fms", S.lat_max / 1000.0);
}

/* ---------- ファームウェアの更新 ----------
 * Console の送り方(app/src-tauri/src/ota.rs)と同じ手順で送る。usb_us は feature report 1 回の時間 */

static void ota_reply(const void *d, uint8_t n) {
    rf_ptx_push(&S.n[ota_side].p, RF_REC_OTA_STATE, d, n, S.now);
}

static bool ota_send(uint8_t code, const void *body, size_t n) {
    uint8_t d[RF_REC_MAX] = {code, 5};
    if (n) {
        memcpy(d + 2, body, n);
    }
    return rf_prx_ota(&S.d, S.now, (uint8_t)ota_side, d, (uint8_t)(n + 2));
}

static void test_update(int side, uint32_t size, double loss, int64_t usb_us, bool typing) {
    uint8_t hash[32], b[26] = {(uint8_t)side, 0};
    uint32_t total = (size + RF_OTA_CHUNK - 1) / RF_OTA_CHUNK, sent = 0, seen = 0;
    int64_t progress, erase_until = 0;

    sim_init(loss);
    run(1500000);
    ota_side = side;
    ota_n = ota_lost = ota_reports = 0;
    memset(&ota_state, 0, sizeof(ota_state));
    ota_sim_start((uint8_t)side, size, ota_reply, hash);
    memcpy(b + 2, &size, 4);
    memcpy(b + 6, hash, 16);
    ota_send(RF_OTA_BEGIN, b, 22);
    ota_send(RF_OTA_BEGIN2, hash + 16, 16);
    S.lat_n = 0;
    S.lat_sum = S.lat_max = 0;
    S.pc_edges = S.left_edges = 0;
    int64_t t0 = S.now, t_data = 0, next_key = S.now;
    bool down[43] = {0};
    progress = S.now;
    while (ota_state.phase != RF_OTA_READY && ota_state.phase != RF_OTA_FAILED && S.now - t0 < 300000000) {
        if (typing && S.now >= next_key) {
            int k = (int)(rnd() % 43);
            down[k] = !down[k];
            key(k, down[k]);
            next_key = S.now + 30000 + rnd() % 60000;
        }
        /* 機器側: 1 ページの消去には 150ms かかる(部分消去と休み) */
        for (int i = 0; i < ota_n; i++) {
            ota_sim_record(ota_q[i], ota_len[i]);
        }
        ota_n = 0;
        if (S.now >= erase_until) {
            if (ota_sim_step()) {
                erase_until = S.now + (ota_state.phase == RF_OTA_ERASING ? 15000 : 3000);
            }
        }
        if (ota_state.next != seen) {
            seen = ota_state.next;
            progress = S.now;
        }
        if (ota_state.phase == RF_OTA_RECEIVING) {
            t_data = t_data ? t_data : S.now;
            if (sent < total && sent < seen + 24u) {
                size_t n = ota_sim_chunk(b, size, sent);
                sent += ota_send(RF_OTA_DATA, b, n);
            } else if (S.now - progress > 200000) {
                int before = ota_reports;
                ota_send(RF_OTA_POLL, NULL, 0);
                for (int i = 0; i < 200 && ota_reports == before; i++) {
                    run(1000);
                    for (int j = 0; j < ota_n; j++) {
                        ota_sim_record(ota_q[j], ota_len[j]);
                    }
                    ota_n = 0;
                }
                sent = seen = ota_state.next;
                progress = S.now;
            }
        } else if (S.now - progress > 250000) {
            ota_send(RF_OTA_POLL, NULL, 0); /* 状態を聞く。左の受信の間隔も短いままになる */
            progress = S.now;
        }
        run(usb_us);
    }
    double sec = (S.now - t_data) / 1e6;
    CHECK(ota_state.phase == RF_OTA_READY, "更新 %d %d next=%u/%u", ota_state.phase, ota_state.err,
          ota_state.next, total);
    CHECK(ota_sim_same(size), "受信した内容");
    CHECK(loss > 0.1 || S.d.n_hop <= 3, "左右の衝突でチャネルを変えない %u", S.d.n_hop);
    CHECK(S.drops[1] + S.drops[2] + S.left_drops == 0, "更新中に切断しない %d %d %d", S.drops[1], S.drops[2],
          S.left_drops);
    run(300000);
    if (typing) {
        same_state("更新中の打鍵");
        CHECK(S.pc_edges == S.left_edges, "変化の回数 %d / %d", S.pc_edges, S.left_edges);
    }
    printf("  %s %u KB 損失 %.0f%% USB %.1fms/回%s: 転送 %.1f 秒(%.1f KB/秒)、受信側で捨てた %d、チャネル変更 %u",
           side == RF_LEFT ? "左" : "右", (unsigned)(size / 1024), loss * 100, usb_us / 1000.0,
           typing ? " + 打鍵" : "", sec, size / sec / 1024, ota_lost, S.d.n_hop);
    if (typing) {
        printf("、左の打鍵 平均 %.2fms 最大 %.2fms", (double)S.lat_sum / S.lat_n / 1000,
               (double)S.lat_max / 1000);
    }
    printf("\n");
    /* 更新が終わると左は 1 秒間隔に戻る。間隔を延ばすときに、ドングルが切断と判断しない */
    memset(S.left_phys, 0, 6);
    S.n[RF_LEFT].p.held = false;
    push_left();
    run(5000000);
    CHECK(S.drops[1] + S.drops[2] + S.left_drops == 0, "更新の後に切断しない %d", S.left_drops);
    ota_sim_end();
    ota_side = 0;
}

/* 途中でドングルが再起動しても、続きから再開できる */
static void test_update_resume(void) {
    uint8_t hash[32], b[26];
    uint32_t size = 0x4000, total = (size + RF_OTA_CHUNK - 1) / RF_OTA_CHUNK;

    sim_init(0.02);
    run(1500000);
    ota_side = RF_LEFT;
    ota_n = 0;
    memset(&ota_state, 0, sizeof(ota_state));
    ota_sim_start(RF_LEFT, size, ota_reply, hash);
    CHECK(!rf_prx_ota(&S.d, S.now, RF_PAIRING, b, 2) && !rf_prx_ota(&S.d, S.now, 3, b, 2), "局の番号");
    for (int round = 0; round < 6 && ota_state.phase != RF_OTA_READY; round++) {
        b[0] = RF_LEFT, b[1] = 0;
        memcpy(b + 2, &size, 4);
        memcpy(b + 6, hash, 16);
        CHECK(ota_send(RF_OTA_BEGIN, b, 22) && ota_send(RF_OTA_BEGIN2, hash + 16, 16), "開始");
        uint32_t had = ota_state.next;
        for (int i = 0; i < 400 && ota_state.phase != RF_OTA_READY; i++) {
            if (ota_state.phase == RF_OTA_RECEIVING && i > 100) {
                uint32_t next = ota_state.next;
                for (uint32_t k = next; k < next + 8 && k < total; k++) {
                    size_t n = ota_sim_chunk(b, size, k);
                    ota_send(RF_OTA_DATA, b, n);
                }
            }
            for (int j = 0; j < 20; j++) {
                run(1000);
                for (int q = 0; q < ota_n; q++) {
                    ota_sim_record(ota_q[q], ota_len[q]);
                }
                ota_n = 0;
                ota_sim_step();
            }
            if (round < 2 && i == 130) {
                break;
            }
        }
        CHECK(ota_state.next >= had && ota_state.next, "続きから %u → %u", had, ota_state.next);
        if (round < 2) {
            dongle_off();
            CHECK(ota_state.phase == RF_OTA_RECEIVING, "途中 %d", ota_state.phase);
            run(1000000);
            dongle_boot(true);
            CHECK(!ota_send(RF_OTA_POLL, NULL, 0), "つながる前は送れない");
            run(3000000);
        }
    }
    CHECK(ota_state.phase == RF_OTA_READY && ota_sim_same(size), "再開後の完了");
    ota_sim_end();
    ota_side = 0;
}

/* 右の無線使用時間から平均電流を見積もる(RF.md の表の元) */
static void test_power(void) {
    static const struct {
        const char *name;
        int64_t warm;
        bool active;
    } c[] = {{"操作中", 500000, true}, {"無操作 2〜30 秒", 4000000, false}, {"無操作 30 秒以降", 32000000, false}};
    for (int i = 0; i < 3; i++) {
        sim_init(0);
        run(c[i].warm);
        int64_t t0 = S.now, tx[3], rx[3];
        uint32_t cnt[3];
        for (int s = 1; s < 3; s++) {
            tx[s] = S.n[s].tx_time, rx[s] = S.n[s].rx_time, cnt[s] = S.n[s].p.n_tx;
        }
        for (int j = 0; j < 500; j++) {
            if (c[i].active) {
                rf_ptx_activity(&S.n[2].p, S.now);
            }
            run(10000);
        }
        double T = (double)(S.now - t0);
        for (int s = 2; s > 0; s--) {
            double txd = (S.n[s].tx_time - tx[s]) / T, rxd = (S.n[s].rx_time - rx[s]) / T;
            printf("  %s %s: 1 秒あたり %.0f 往復、送信 %.2f%% 受信 %.2f%%\n", s == 2 ? "右" : "左",
                   c[i].name, (S.n[s].p.n_tx - cnt[s]) / T * 1e6, txd * 100, rxd * 100);
        }
    }
}

#define RUN(t)                                                                                     \
    do {                                                                                           \
        printf("%s\n", #t);                                                                        \
        t;                                                                                         \
    } while (0)

static void test_order(void) {
    struct rf_order q = {.keys = {{100, 1, true}, {103, 1, false}}, .count = 2};
    struct rf_local_key key;
    /* 左が 102ms に押され、106ms に右が受信した場合、右の解放より前に処理します。 */
    int64_t at = rf_left_time(106000, 4000 / RF_AGE_UNIT_US);
    CHECK(at == 102, "左の押下時刻");
    CHECK(rf_order_pop(&q, at, &key) && key.down && key.pos == 1, "右の押下が先");
    CHECK(!rf_order_pop(&q, at, &key), "左の後の右の解放は保留");
    CHECK(!rf_order_pop(&q, 108 - RF_ORDER_MS, &key), "待機中");
    CHECK(rf_order_pop(&q, 109 - RF_ORDER_MS, &key) && !key.down, "期限で解放");
    CHECK(!rf_order_pop(&q, INT64_MAX, &key), "二重送信なし");
}

static void test_retry_spacing(void) {
    sim_init(0);
    run(500000);
    struct rf_ptx l = S.n[RF_LEFT].p, r = S.n[RF_RIGHT].p;
    l.fails = r.fails = 0;
    rf_ptx_result(&l, S.now, NULL);
    rf_ptx_result(&r, S.now, NULL);
    CHECK(r.not_before - l.not_before >= 900, "再送時に左の往復時間を確保");
    for (int i = 0; i < 30 && l.state == RF_PTX_LINKED; i++) {
        rf_ptx_result(&l, S.now + i * 1500, NULL);
    }
    CHECK(l.recovery_until > S.now && l.up, "接続を維持して送信間隔を短縮");
}

int main(void) {
    RUN(test_crypto());
    RUN(test_queue());
    RUN(test_host_guess());
    RUN(test_host_probe());
    RUN(test_host_os());
    RUN(test_typing(0, false));
    RUN(test_typing(0, true));
    RUN(test_typing(0.1, true));
    RUN(test_typing(0.3, true));
    RUN(test_right_latency(0));
    RUN(test_right_latency(0.05));
    RUN(test_first_key(1000000, 100));
    RUN(test_first_key(5000000, 60));
    RUN(test_first_key(35000000, 30));
    RUN(test_dongle_restart());
    RUN(test_dongle_absent());
    RUN(test_jam());
    RUN(test_left_lost());
    RUN(test_busy());
    RUN(test_replay());
    RUN(test_nonce());
    RUN(test_live());
    RUN(test_host_relay());
    RUN(test_mode());
    RUN(test_peer(0));
    RUN(test_peer(0.1));
    RUN(test_pairing(0));
    RUN(test_pairing(0.2));
    RUN(test_slots(0));
    RUN(test_slots(0.1));
    RUN(test_slot_command(0, true));
    RUN(test_slot_command(0.2, true));
    RUN(test_slot_command(0, false));
    RUN(test_bad_channels());
    RUN(test_hop_clean());
    RUN(test_update(RF_RIGHT, 317184, 0, 2000, false));
    RUN(test_update(RF_LEFT, 211712, 0, 2000, false));
    RUN(test_update(RF_RIGHT, 100000, 0.05, 2000, true));
    RUN(test_update(RF_LEFT, 100000, 0.05, 2000, true));
    RUN(test_update(RF_LEFT, 40000, 0.3, 1000, true));
    RUN(test_update(RF_LEFT, 40000, 0, 200, true));
    RUN(test_update(RF_RIGHT, 40000, 0, 200, true));
    RUN(test_update_resume());
    RUN(test_power());
    RUN(test_order());
    RUN(test_retry_spacing());
    int n;
    failures += test_ota(&n);
    checks += n;
    printf("%d 件中 %d 件が失敗\n", checks, failures);
    return failures != 0;
}
