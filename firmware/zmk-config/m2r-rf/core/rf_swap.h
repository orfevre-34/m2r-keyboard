/*
 * 受信した内容(後半)を、動作中のアプリ(前半)へ写す手順。
 *
 * 実機では RAM に置いた関数の中で、割り込みを止めて実行する。関数呼び出しにすると、呼び出し先が
 * フラッシュに残る恐れがあるので、すべてその場に展開する。使う前に次の 3 つを定義する。
 *   SWAP_ERASE(addr)        1 ページを消去する
 *   SWAP_WRITE(addr, word)  4 バイトを書く
 *   SWAP_READ(addr)         4 バイトを読む
 * ホストのテストでは、これらを配列の操作に置き換え、任意の時点の電源断を試す。
 *
 * 順序:
 *   1. 先頭のページを消す。先頭の 2 ワードがどちらも 0xffffffff になり、ブートローダーは
 *      アプリを無効と判定して UF2 の書き込みモードに留まる
 *   2. 2 ページ目以降を写し、照合する
 *   3. 先頭のページを、3 ワード目から写して照合する。最後に 2 ワード目、1 ワード目の順で書く
 * 1 が終わってから 3 の最後の 2 ワードまでの間(全体のほぼすべて)に電源が切れたら、必ず UF2 の書き込み
 * モードになる。例外は、1 の消去の最中(約 85ms)と最後の 2 ワードの間(約 80us)で、先頭の 2 ワードの
 * 一部だけが残ると、壊れたアプリが有効と判定されうる。その場合も、ブートローダーは変えていないので、
 * リセットの 2 回押しで UF2 の書き込みモードに入れる。
 */
#pragma once

#include "rf_ota.h"

#define SWAP_BLANK 0xffffffffu
#define SWAP_TRIES 3

/* 1 ページを写して照合する。先頭のページは、最初の 2 ワードを消したままにする */
#define SWAP_PAGE(at, size, ok)                                                                    \
    do {                                                                                           \
        uint32_t first_ = (at) ? 0 : 8;                                                            \
        uint32_t end_ = (size) - (at) < RF_OTA_PAGE ? (size) - (at) : RF_OTA_PAGE;                 \
        (ok) = false;                                                                              \
        for (int try_ = 0; try_ < SWAP_TRIES && !(ok); try_++) {                                   \
            SWAP_ERASE(RF_OTA_APP + (at));                                                         \
            for (uint32_t i_ = first_; i_ < end_; i_ += 4) {                                       \
                uint32_t v_ = SWAP_READ(RF_OTA_STAGE + (at) + i_);                                 \
                if (v_ != SWAP_BLANK) {                                                            \
                    SWAP_WRITE(RF_OTA_APP + (at) + i_, v_);                                        \
                }                                                                                  \
            }                                                                                      \
            (ok) = true;                                                                           \
            for (uint32_t i_ = first_; i_ < end_; i_ += 4) {                                       \
                if (SWAP_READ(RF_OTA_APP + (at) + i_) != SWAP_READ(RF_OTA_STAGE + (at) + i_)) {    \
                    (ok) = false;                                                                  \
                    break;                                                                         \
                }                                                                                  \
            }                                                                                      \
        }                                                                                          \
    } while (0)

/* done が true なら新しいアプリで起動できる。false なら先頭のページを消した状態で終わる */
#define SWAP_RUN(size, done)                                                                       \
    do {                                                                                           \
        bool good_ = true;                                                                         \
        (done) = false;                                                                            \
        SWAP_ERASE(RF_OTA_APP);                                                                    \
        for (uint32_t at_ = RF_OTA_PAGE; at_ < (size) && good_; at_ += RF_OTA_PAGE) {              \
            SWAP_PAGE(at_, size, good_);                                                           \
        }                                                                                          \
        if (good_) {                                                                               \
            SWAP_PAGE(0u, size, good_);                                                            \
        }                                                                                          \
        if (good_) {                                                                               \
            SWAP_WRITE(RF_OTA_APP + 4, SWAP_READ(RF_OTA_STAGE + 4));                               \
            SWAP_WRITE(RF_OTA_APP, SWAP_READ(RF_OTA_STAGE));                                       \
            (done) = SWAP_READ(RF_OTA_APP) == SWAP_READ(RF_OTA_STAGE) &&                           \
                     SWAP_READ(RF_OTA_APP + 4) == SWAP_READ(RF_OTA_STAGE + 4);                     \
        }                                                                                          \
        if (!(done)) {                                                                             \
            SWAP_ERASE(RF_OTA_APP);                                                                \
        }                                                                                          \
    } while (0)
