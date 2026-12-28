#include "rf_host.h"

#include <string.h>

/*
 * 並びの特徴は、QMK が実機で集めた記録(quantum/os_detection/tests/os_detection.cpp のコメントと
 * テスト)を参考にした。判定のコードは独自のもの。
 *   Windows: 255 バイトで 2 回続けて読み、次に言語 ID を 4 バイトで読む(FF, FF, 04)か、後から
 *            512 バイト以上で読む(HID を開くアプリの要求。M2R のドングルと Windows 11 で確認)。
 *            2 バイトでは読まない
 *   macOS:   先に 2 バイトだけ読んで長さを調べ、その長さで読み直す(02, 長さ)。これを 2 つ以上の
 *            文字列で行い、その後に 255 バイトでも読む
 * iOS と iPadOS は macOS の並びから最後の 255 バイトの要求を除いたもの、Linux は 255 バイトだけ、
 * ゲーム機は 02, 04 や 82 で始まるもので、どれも「不明」とする。
 */
#define LEN_ALL 0xFF
#define LEN_WIN_HID 0x200 /* Linux は 255 バイトまでしか要求しない */

static uint8_t guess_mac(const uint16_t *len, size_t n) {
    size_t i = 0, pairs = 0;

    /* 文字列記述子の長さは「2 + 文字数 * 2」。言語 ID(4)から読み直すのは PS5 で、macOS ではない */
    while (i + 1 < n && len[i] == 2 && len[i + 1] > 4 && len[i + 1] < LEN_ALL &&
           len[i + 1] % 2 == 0) {
        i += 2;
        pairs++;
    }
    if (pairs < 2) {
        return RF_OS_UNKNOWN;
    }
    for (; i < n; i++) {
        if (len[i] == LEN_ALL) {
            return RF_OS_MACOS;
        }
    }
    return RF_OS_UNKNOWN;
}

uint8_t rf_host_guess(const uint16_t *len, size_t n) {
    if (n > 0 && len[0] == 2) {
        return guess_mac(len, n);
    }

    bool windows = false;
    for (size_t i = 0; i < n; i++) {
        if (len[i] == 2) {
            return RF_OS_UNKNOWN;
        }
        windows |= i >= 2 && len[i - 2] == LEN_ALL && len[i - 1] == LEN_ALL && len[i] == 4;
        windows |= i >= 2 && len[0] == LEN_ALL && len[1] == LEN_ALL && len[i] >= LEN_WIN_HID;
    }
    return windows ? RF_OS_WINDOWS : RF_OS_UNKNOWN;
}

void rf_host_reset(struct rf_host_probe *p) {
    uint16_t next = (uint16_t)(p->epoch + 1);

    memset(p, 0, sizeof(*p));
    p->epoch = next ? next : 1;
}

void rf_host_request(struct rf_host_probe *p, uint16_t wlength, int64_t now) {
    if (p->count < RF_HOST_LOG) {
        p->len[p->count] = wlength;
    }
    if (p->count < UINT8_MAX) {
        p->count++;
    }
    p->last = now;
}

bool rf_host_poll(struct rf_host_probe *p, bool configured, int64_t now) {
    if (p->os || !configured || p->count == p->judged || now - p->last < RF_HOST_QUIET_US) {
        return false;
    }
    p->judged = p->count;
    p->os = rf_host_guess(p->len, p->count < RF_HOST_LOG ? p->count : RF_HOST_LOG);
    return p->os != RF_OS_UNKNOWN;
}

uint8_t rf_host_os_value(const struct rf_host_os *h) { return h->manual ? h->manual : h->last; }

static bool remember(struct rf_host_os *h, uint8_t os) {
    bool changed = h->last != os;

    h->last = os;
    return changed;
}

bool rf_host_os_notify(struct rf_host_os *h, uint8_t os) {
    h->notified = os;
    return remember(h, os);
}

bool rf_host_os_report(struct rf_host_os *h, uint16_t epoch, uint8_t os) {
    if (h->epoch != epoch) { /* 別の PC に挿し替えたかもしれない。前の PC の通知は使わない */
        h->epoch = epoch;
        h->notified = RF_OS_UNKNOWN;
    }
    h->guess = os;
    return os && !h->notified && remember(h, os);
}
