#include <zephyr/kernel.h>
#include <zmk/events/position_state_changed.h>
#include <nrfx.h>

// Only accept a physical chord on the target half during startup.
#if IS_ENABLED(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
static const uint8_t keys[] = {5, 9, 6, 8};
#else
static const uint8_t keys[] = {0, 4, 1, 3};
#endif
static atomic_t held;

static void enter_dfu(struct k_work *work) {
    int mask = atomic_get(&held);
    if (mask == 7 || mask == 11) {
        NRF_POWER->GPREGRET = mask == 7 ? 0x4e : 0xa8;
        NVIC_SystemReset();
    }
}
static K_WORK_DELAYABLE_DEFINE(dfu, enter_dfu);

static int check_keys(const zmk_event_t *eh) {
    const struct zmk_position_state_changed *ev = as_zmk_position_state_changed(eh);
    if (ev->source != ZMK_POSITION_STATE_CHANGE_SOURCE_LOCAL || k_uptime_get() > 10000) {
        return ZMK_EV_EVENT_BUBBLE;
    }
    for (int i = 0; i < ARRAY_SIZE(keys); i++) {
        if (ev->position == keys[i]) {
            atomic_set_bit_to(&held, i, ev->state);
            if (k_uptime_get() < 6000) {
                k_work_reschedule(&dfu, K_SECONDS(3));
            } else {
                k_work_cancel_delayable(&dfu);
            }
        }
    }
    return ZMK_EV_EVENT_BUBBLE;
}

ZMK_LISTENER(m2r_dfu, check_keys);
ZMK_SUBSCRIPTION(m2r_dfu, zmk_position_state_changed);
