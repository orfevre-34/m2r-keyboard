#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* 失敗の件数を返す */
int test_ota(int *n_checks);

/* 無線の模擬実行につなぐ、更新を受ける側の機器 */
void ota_sim_start(uint8_t side, uint32_t size, void (*send)(const void *, uint8_t), uint8_t hash[32]);
void ota_sim_record(const uint8_t *d, size_t n);
bool ota_sim_step(void);
size_t ota_sim_chunk(uint8_t *b, uint32_t size, uint32_t index);
bool ota_sim_same(uint32_t size);
void ota_sim_end(void);
