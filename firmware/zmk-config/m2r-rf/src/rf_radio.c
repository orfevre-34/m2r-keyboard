#include "rf_radio.h"

#include <nrf.h>
#include <zephyr/irq.h>
#include <zephyr/kernel.h>

/* TIMER0 と、RADIO との間に固定で配線された PPI(BLE のコントローラーと同じ組み合わせ) */
#define PPI_TIMEOUT BIT(22) /* TIMER0 COMPARE[1] → RADIO DISABLE */
#define PPI_CANCEL BIT(26)  /* RADIO ADDRESS → TIMER0 CAPTURE[1](受信が始まったら時間切れを取り消す) */

/* ペアリング用の公開アドレス。ネットワーク鍵を共有する前だけ使う */
#define PAIR_BASE 0x4B9D71u
#define PAIR_PREFIX 0xD2u

#define TX_POWER RADIO_TXPOWER_TXPOWER_Pos8dBm
/* 鍵を渡す側(右)は、近くに置いた機器だけに届くよう出力を下げる。ドングルの返信は公開鍵と
 * 受領だけで、秘密を含まないので下げない */
#if defined(CONFIG_ZMK_SPLIT)
#define TX_POWER_PAIR RADIO_TXPOWER_TXPOWER_Neg12dBm
#else
#define TX_POWER_PAIR TX_POWER
#endif

static void (*done_cb)(void);

static void on_disabled(void *arg) {
    ARG_UNUSED(arg);
    NRF_RADIO->EVENTS_DISABLED = 0;
    (void)NRF_RADIO->EVENTS_DISABLED; /* クリアが届く前に割り込みから抜けない */
    NRF_TIMER0->TASKS_STOP = 1;
    NRF_PPI->CHENCLR = PPI_TIMEOUT | PPI_CANCEL;
    done_cb();
}

#if defined(CONFIG_BT_LL_SW_SPLIT)
/* RADIO の割り込みベクターは BLE のコントローラーが静的に使っている。割り込みの処理は登録された
 * 関数を呼ぶだけなので、bt_enable を呼ばないモードではここへ登録して使う */
void radio_isr_set(void (*cb)(void *), void *param);
#else
static void radio_isr(const void *arg) {
    ARG_UNUSED(arg);
    if (NRF_RADIO->EVENTS_DISABLED) {
        on_disabled(NULL);
    }
}
#endif

void rf_radio_init(void (*done)(void)) {
    done_cb = done;

    NRF_RADIO->POWER = 0;
    (void)NRF_RADIO->POWER;
    NRF_RADIO->POWER = 1;

    NRF_RADIO->MODE = RADIO_MODE_MODE_Ble_2Mbit << RADIO_MODE_MODE_Pos;
    NRF_RADIO->MODECNF0 = (RADIO_MODECNF0_RU_Fast << RADIO_MODECNF0_RU_Pos) |
                          (RADIO_MODECNF0_DTX_Center << RADIO_MODECNF0_DTX_Pos);
    NRF_RADIO->PCNF0 = (8u << RADIO_PCNF0_LFLEN_Pos) | (1u << RADIO_PCNF0_S0LEN_Pos) |
                       (RADIO_PCNF0_PLEN_16bit << RADIO_PCNF0_PLEN_Pos);
    NRF_RADIO->PCNF1 = ((RF_FRAME_MAX - RF_HDR_LEN) << RADIO_PCNF1_MAXLEN_Pos) |
                       (3u << RADIO_PCNF1_BALEN_Pos) |
                       (RADIO_PCNF1_ENDIAN_Little << RADIO_PCNF1_ENDIAN_Pos) |
                       (RADIO_PCNF1_WHITEEN_Enabled << RADIO_PCNF1_WHITEEN_Pos);
    NRF_RADIO->CRCCNF = (RADIO_CRCCNF_LEN_Three << RADIO_CRCCNF_LEN_Pos) |
                        (RADIO_CRCCNF_SKIPADDR_Skip << RADIO_CRCCNF_SKIPADDR_Pos);
    NRF_RADIO->CRCPOLY = 0x00065B;
    NRF_RADIO->CRCINIT = 0x4D3252;
    NRF_RADIO->SHORTS = RADIO_SHORTS_READY_START_Msk | RADIO_SHORTS_END_DISABLE_Msk;
    /* 3 バイトのベースは BASEn の上位 3 バイトに置く */
    NRF_RADIO->BASE0 = PAIR_BASE << 8;
    NRF_RADIO->PREFIX0 = PAIR_PREFIX;

    NRF_TIMER0->TASKS_STOP = 1;
    NRF_TIMER0->MODE = TIMER_MODE_MODE_Timer;
    NRF_TIMER0->BITMODE = TIMER_BITMODE_BITMODE_32Bit;
    NRF_TIMER0->PRESCALER = 4; /* 1MHz */
    NRF_TIMER0->SHORTS = 0;
    NRF_TIMER0->INTENCLR = 0xffffffff;

#if defined(CONFIG_BT_LL_SW_SPLIT)
    radio_isr_set(on_disabled, NULL);
#else
    IRQ_CONNECT(RADIO_IRQn, 0, radio_isr, NULL, 0);
    NRF_RADIO->INTENSET = RADIO_INTENSET_DISABLED_Msk;
    irq_enable(RADIO_IRQn);
#endif
}

void rf_radio_set_net(const struct rf_net *n) {
    NRF_RADIO->BASE1 =
        ((uint32_t)n->base[0] << 8) | ((uint32_t)n->base[1] << 16) | ((uint32_t)n->base[2] << 24);
    NRF_RADIO->PREFIX0 = PAIR_PREFIX | ((uint32_t)n->prefix[RF_LEFT] << 8) |
                         ((uint32_t)n->prefix[RF_RIGHT] << 16);
}

static void prepare(const uint8_t *f, uint8_t chan) {
    NRF_RADIO->PACKETPTR = (uint32_t)f;
    NRF_RADIO->FREQUENCY = rf_channels[chan];
    NRF_RADIO->DATAWHITEIV = rf_channels[chan] & 0x3f;
    NRF_RADIO->EVENTS_END = 0;
    NRF_RADIO->EVENTS_DISABLED = 0;
    (void)NRF_RADIO->EVENTS_DISABLED;
}

void rf_radio_tx(const uint8_t *f, uint8_t chan, uint8_t station) {
    prepare(f, chan);
    NRF_RADIO->TXADDRESS = station;
    NRF_RADIO->TXPOWER = station == RF_PAIRING ? TX_POWER_PAIR : TX_POWER;
    __DMB();
    NRF_RADIO->TASKS_TXEN = 1;
}

void rf_radio_rx(uint8_t *f, uint8_t chan, uint8_t stations, uint32_t timeout_us) {
    prepare(f, chan);
    NRF_RADIO->RXADDRESSES = stations;
    if (timeout_us) {
        NRF_TIMER0->TASKS_STOP = 1;
        NRF_TIMER0->TASKS_CLEAR = 1;
        NRF_TIMER0->EVENTS_COMPARE[1] = 0;
        NRF_TIMER0->CC[1] = timeout_us;
        NRF_PPI->CHENSET = PPI_TIMEOUT | PPI_CANCEL;
        NRF_TIMER0->TASKS_START = 1;
    }
    NRF_RADIO->TASKS_RXEN = 1;
}

void rf_radio_disable(void) { NRF_RADIO->TASKS_DISABLE = 1; }

/* 受信を始めてから RSSI が落ち着くまで(nRF52840 の RSSISETTLE は 15us) */
#define RSSI_SETTLE_US 20

static bool wait_event(volatile uint32_t *event, uint32_t us) {
    for (uint32_t i = 0; !*event && i < us; i++) {
        k_busy_wait(1);
    }
    return *event != 0;
}

int rf_radio_noise(uint8_t chan) {
    uint32_t addresses = NRF_RADIO->RXADDRESSES;
    int dbm = 0;

    /* 受け付ける局をなくして、フレームを受信しない(END も出ない)状態で受信機だけを動かす */
    NRF_RADIO->RXADDRESSES = 0;
    NRF_RADIO->FREQUENCY = rf_channels[chan];
    NRF_RADIO->EVENTS_READY = 0;
    NRF_RADIO->EVENTS_RSSIEND = 0;
    NRF_RADIO->EVENTS_DISABLED = 0;
    __DMB();
    NRF_RADIO->TASKS_RXEN = 1; /* SHORTS の READY_START で受信が始まる */
    if (wait_event(&NRF_RADIO->EVENTS_READY, 100)) {
        k_busy_wait(RSSI_SETTLE_US);
        NRF_RADIO->TASKS_RSSISTART = 1;
        if (wait_event(&NRF_RADIO->EVENTS_RSSIEND, 10)) {
            dbm = -(int)(NRF_RADIO->RSSISAMPLE & RADIO_RSSISAMPLE_RSSISAMPLE_Msk);
        }
    }
    NRF_RADIO->TASKS_DISABLE = 1;
    wait_event(&NRF_RADIO->EVENTS_DISABLED, 20);
    /* 止めたときの DISABLED で、割り込みがもう一度呼ばれないようにする */
    NRF_RADIO->EVENTS_DISABLED = 0;
    (void)NRF_RADIO->EVENTS_DISABLED;
    NVIC_ClearPendingIRQ(RADIO_IRQn);
    NRF_RADIO->RXADDRESSES = addresses;
    return dbm;
}

bool rf_radio_received(const uint8_t *f, uint8_t *station) {
    if (!NRF_RADIO->EVENTS_END || !(NRF_RADIO->CRCSTATUS & RADIO_CRCSTATUS_CRCSTATUS_Msk)) {
        return false;
    }
    __DMB();
    *station = NRF_RADIO->RXMATCH;
    return f[1] <= RF_FRAME_MAX - RF_HDR_LEN;
}

int64_t rf_now(void) { return k_ticks_to_us_floor64(k_uptime_ticks()); }
