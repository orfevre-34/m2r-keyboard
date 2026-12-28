/*
 * 受信したファームウェアへの入れ替え。手順と、途中で電源が切れたときの動作は core/rf_swap.h を参照。
 *
 * 前半を消すと、フラッシュ上の関数・定数・割り込みベクターは使えなくなる。そこで、この関数は RAM に
 * 置き、割り込みを止めて呼ぶ。呼び出す関数はすべてその場に展開する。CMakeLists.txt で、memcpy などの
 * 呼び出しやジャンプテーブルをコンパイラーが作らないように指定している。変更したら、RF.md の手順で
 * 逆アセンブルを確かめる。
 */
#include <nrf.h>
#include <zephyr/toolchain.h>

#include "rf_swap.h"

static ALWAYS_INLINE void ready(void) {
    while (!NRF_NVMC->READY) {
        if (NRF_WDT->RUNSTATUS) { /* いまの構成では動いていない */
            for (int i = 0; i < 8; i++) {
                NRF_WDT->RR[i] = 0x6E524635;
            }
        }
    }
}

static ALWAYS_INLINE void mode(uint32_t config) {
    ready();
    NRF_NVMC->CONFIG = config;
    __ISB();
    __DSB();
}

static ALWAYS_INLINE void erase(uint32_t addr) {
    mode(NVMC_CONFIG_WEN_Een);
    NRF_NVMC->ERASEPAGE = addr;
    mode(NVMC_CONFIG_WEN_Ren);
}

static ALWAYS_INLINE void write(uint32_t addr, uint32_t word) {
    mode(NVMC_CONFIG_WEN_Wen);
    *(volatile uint32_t *)addr = word;
    mode(NVMC_CONFIG_WEN_Ren);
}

#define SWAP_ERASE(a) erase(a)
#define SWAP_WRITE(a, w) write(a, w)
#define SWAP_READ(a) (*(volatile uint32_t *)(a))

/* 割り込みを止めてから呼ぶ。戻らない */
__ramfunc void m2r_rf_swap(uint32_t size) {
    bool done;

    SWAP_RUN(size, done);
    (void)done; /* 失敗なら先頭が消えているので、ブートローダーは UF2 の書き込みモードに留まる */

    NRF_POWER->GPREGRET = 0;
    __DSB();
    SCB->AIRCR = (0x5FAUL << SCB_AIRCR_VECTKEY_Pos) | (SCB->AIRCR & SCB_AIRCR_PRIGROUP_Msk) |
                 SCB_AIRCR_SYSRESETREQ_Msk;
    __DSB();
    for (;;) {
    }
}
