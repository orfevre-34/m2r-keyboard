/* zmk-rgbled-widget の widget.c に -include で読み込ませ、接続時の色をモードで変える。
 * BLE では元の設定の色(青)、2.4GHz では紫で光る。widget.c は書き換えない */
#pragma once

#include <stdbool.h>

bool m2r_rf_active(void);

enum { M2R_LED_BLE = CONFIG_RGBLED_WIDGET_CONN_COLOR_CONNECTED, M2R_LED_RF = 5 /* 赤 + 青 */ };
#undef CONFIG_RGBLED_WIDGET_CONN_COLOR_CONNECTED
#define CONFIG_RGBLED_WIDGET_CONN_COLOR_CONNECTED (m2r_rf_active() ? M2R_LED_RF : M2R_LED_BLE)
