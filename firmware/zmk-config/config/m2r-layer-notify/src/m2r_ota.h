#pragma once

#include <stdint.h>

/* 誤送信で再起動しないための確認用の値。Console は 'O','T','A','!' の順に送る */
#define M2R_OTA_CONFIRM 0x2141544FU

/* 少し待ってから、この片側を OTA モードで再起動する */
void m2r_ota_restart(void);
/* 右だけ: 左を OTA モードで再起動させる。左とつながっていなければ -ENOTCONN */
int m2r_ota_restart_left(void);
