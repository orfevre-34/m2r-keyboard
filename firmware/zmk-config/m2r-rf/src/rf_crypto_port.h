/* AES-128(NRF_ECB)と、割り込みから取り出せる乱数。BLE のコントローラーが動いている間は使わない。 */
#pragma once

void rf_crypto_port_init(void);
