/*
 * M2R 無線(2.4GHz 独自方式)の暗号処理。AES-128 のブロック暗号化だけを外から与える。
 *   CMAC: RFC 4493、CCM: RFC 3610(L = 2、M = 8、ノンス 13 バイト)
 * Zephyr に依存しないので、ホストでも同じソースをテストできる。
 */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define RF_KEY_LEN 16
#define RF_MIC_LEN 8
#define RF_NONCE_LEN 13

/* 環境ごとに実装する(実機: NRF_ECB、ホスト: ソフトウェア AES) */
void rf_aes128(const uint8_t key[16], const uint8_t in[16], uint8_t out[16]);

void rf_cmac(const uint8_t key[16], const uint8_t *msg, size_t len, uint8_t mac[16]);

/* aad は 14 バイト以下。out には len バイトの暗号文を書く(in と同じ領域でもよい) */
void rf_ccm_seal(const uint8_t key[16], const uint8_t nonce[RF_NONCE_LEN], const uint8_t *aad,
                 size_t aad_len, const uint8_t *in, size_t len, uint8_t *out,
                 uint8_t mic[RF_MIC_LEN]);
bool rf_ccm_open(const uint8_t key[16], const uint8_t nonce[RF_NONCE_LEN], const uint8_t *aad,
                 size_t aad_len, const uint8_t *in, size_t len, uint8_t *out,
                 const uint8_t mic[RF_MIC_LEN]);

/* 実行時間が内容に依存しない比較 */
bool rf_equal(const uint8_t *a, const uint8_t *b, size_t len);
