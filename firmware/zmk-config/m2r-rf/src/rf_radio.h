/*
 * nRF52840 の RADIO を直接使う送受信。nRF52840 Product Specification の RADIO / TIMER / PPI の章に
 * 基づく。1 回の送信または受信が終わる(RADIO が DISABLED になる)たびに done を割り込みから呼ぶ。
 */
#pragma once

#include <stdbool.h>
#include <stdint.h>

#include "rf_proto.h"

void rf_radio_init(void (*done)(void));
void rf_radio_set_net(const struct rf_net *n);
/* f は RAM 上に置き、終わるまで変更しない */
void rf_radio_tx(const uint8_t *f, uint8_t chan, uint8_t station);
/* stations は受け付ける局のビット集合。timeout_us が 0 なら受信するまで待つ */
void rf_radio_rx(uint8_t *f, uint8_t chan, uint8_t stations, uint32_t timeout_us);
/* 受信を中断する。done が呼ばれる */
void rf_radio_disable(void);
/* 直前の受信が正しいフレームで終わったか。station に受け付けた局を返す */
bool rf_radio_received(const uint8_t *f, uint8_t *station);
/* RADIO が止まっている(done が呼ばれた後の)状態から呼ぶ。chan の雑音の強さ(dBm)を測り、止めた状態に
 * 戻す。約 60us 待つので、割り込みの中から呼ぶ。測れなければ 0 */
int rf_radio_noise(uint8_t chan);

/* 起動時からの時刻(us)。システムクロックの分解能(約 30us)で進む */
int64_t rf_now(void);
