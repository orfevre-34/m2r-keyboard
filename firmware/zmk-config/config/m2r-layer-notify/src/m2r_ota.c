/*
 * Bluetooth でのファームウェア更新(OTA)のための再起動。
 * M2R Console の要求(layer_gatt.c の 0x05)で、GPREGRET に 0xA8 を書いてリセットすると、Adafruit
 * ブートローダーが OTA モード(AdaDFU)で待ち受ける。左は、右からこのビヘイビアを呼び出して再起動する。
 */
#define DT_DRV_COMPAT m2r_behavior_ota

#include "m2r_ota.h"

#include <drivers/behavior.h>
#include <errno.h>
#include <nrfx.h>
#include <zephyr/device.h>
#include <zephyr/kernel.h>
#include <zmk/behavior.h>

/* settings_reset には m2r_ota のノードがない */
#if DT_HAS_COMPAT_STATUS_OKAY(DT_DRV_COMPAT)

#define DFU_MAGIC_OTA_RESET 0xA8

BUILD_ASSERT(sizeof(DT_NODE_FULL_NAME(DT_DRV_INST(0))) <= 9,
             "左右間で送れるビヘイビア名は 8 文字まで");

static void restart(struct k_work *work) {
    NRF_POWER->GPREGRET = DFU_MAGIC_OTA_RESET;
    __DSB();
    NVIC_SystemReset();
}
static K_WORK_DELAYABLE_DEFINE(restart_work, restart);

/* 要求への応答を返し終えてから再起動する */
void m2r_ota_restart(void) { k_work_schedule(&restart_work, K_MSEC(300)); }

static int pressed(struct zmk_behavior_binding *b, struct zmk_behavior_binding_event ev) {
    if (b->param1 != M2R_OTA_CONFIRM || b->param2 != ~M2R_OTA_CONFIRM) {
        return -EINVAL; /* 誤ってキーに割り当てても再起動しない */
    }
    m2r_ota_restart();
    return ZMK_BEHAVIOR_OPAQUE;
}
static int released(struct zmk_behavior_binding *b, struct zmk_behavior_binding_event ev) {
    return ZMK_BEHAVIOR_OPAQUE;
}
static const struct behavior_driver_api api = {
    .binding_pressed = pressed,
    .binding_released = released,
#if IS_ENABLED(CONFIG_ZMK_BEHAVIOR_METADATA)
    .get_parameter_metadata = zmk_behavior_get_empty_param_metadata,
#endif
};
BEHAVIOR_DT_INST_DEFINE(0, NULL, NULL, NULL, NULL, POST_KERNEL, CONFIG_KERNEL_INIT_PRIORITY_DEFAULT,
                        &api);

#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
#include <zmk/split/central.h>
#include <zmk/split/transport/central.h>

extern const struct zmk_split_transport_central *active_transport; /* ZMK の split/central.c */

int m2r_ota_restart_left(void) {
    uint8_t ids[ZMK_SPLIT_CENTRAL_PERIPHERAL_COUNT];
    struct zmk_behavior_binding b = {.behavior_dev = DEVICE_DT_NAME(DT_DRV_INST(0)),
                                     .param1 = M2R_OTA_CONFIRM,
                                     .param2 = ~M2R_OTA_CONFIRM};
    struct zmk_behavior_binding_event ev = {.timestamp = k_uptime_get()};

    if (!active_transport || !active_transport->api->get_available_source_ids ||
        active_transport->api->get_available_source_ids(ids) < 1) {
        return -ENOTCONN;
    }
    return zmk_split_central_invoke_behavior(ids[0], &b, ev, true);
}
#endif

#endif /* DT_HAS_COMPAT_STATUS_OKAY(DT_DRV_COMPAT) */
