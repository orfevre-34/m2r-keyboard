#pragma once

#include <stddef.h>
#include <stdint.h>

/* Action (0 game, 1 alphabet), then ASCII outputs for A through Z. */
#define M2R_ASSIGN_SIZE 27
uint8_t m2r_mode(void);
int m2r_assignment_save(const uint8_t *data, size_t len);
void m2r_assignment_read(uint8_t *out);
