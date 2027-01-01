/* Central only. Keep the Studio keymap intact; select a behavior at key-down. */
#include <string.h>
#include <zephyr/settings/settings.h>
#include "m2r_layout.h"
#include <zephyr/device.h>
#include <zephyr/kernel.h>
#include <zephyr/sys/atomic.h>
#include <drivers/behavior.h>
#include <zmk/behavior.h>

#define POSITION_COUNT DT_PROP_LEN(DT_NODELABEL(default_transform), map)
#define ENCODER_POSITION 15 /* RC(1,5), not the rotation sensor or the F24 keycode */
#define DOUBLE_MS 250
#define BEHAVIOR(label) DEVICE_DT_NAME(DT_NODELABEL(label))
#include <zmk/keymap.h>
#include <dt-bindings/zmk/keys.h>

/* 0 = normal, 1 = game, 2 = alternate alphabet. Only the assignment persists. */
static atomic_t mode;
static struct k_spinlock layout_lock;
static uint8_t assignment[M2R_ASSIGN_SIZE] = "\0ABCDEFGHIJKLMNOPQRSTUVWXYZ";
#define ASSIGN_KEY "m2r/double"

uint8_t m2r_mode(void) { return atomic_get(&mode); }

static void notify_mode(void) {
#if IS_ENABLED(CONFIG_ZMK_BLE)
    extern void m2r_game_changed(void);
    m2r_game_changed();
#endif
#if IS_ENABLED(CONFIG_M2R_RF)
    extern void m2r_live_status(void);
    m2r_live_status();
#endif
}

static bool valid_assignment(const uint8_t *data) {
    uint32_t seen = 0;
    if (data[0] > 1) return false;
    for (int i = 1; i < M2R_ASSIGN_SIZE; i++) {
        if (data[i] < 'A' || data[i] > 'Z') return false;
        seen |= BIT(data[i] - 'A');
    }
    return seen == BIT(26) - 1;
}

static void apply_assignment(const uint8_t *data) {
    k_spinlock_key_t key = k_spin_lock(&layout_lock);
    memcpy(assignment, data, sizeof(assignment));
    atomic_set(&mode, 0);
    k_spin_unlock(&layout_lock, key);
}

static int load_assignment(const char *name, size_t len, settings_read_cb read_cb, void *arg) {
    uint8_t data[M2R_ASSIGN_SIZE];
    if (len != sizeof(data) || read_cb(arg, data, len) != len || !valid_assignment(data)) {
        return -EINVAL;
    }
    apply_assignment(data);
    return 0;
}
SETTINGS_STATIC_HANDLER_DEFINE(m2r_double, ASSIGN_KEY, NULL, load_assignment, NULL, NULL);

int m2r_assignment_save(const uint8_t *data, size_t len) {
    if (len != M2R_ASSIGN_SIZE || !valid_assignment(data)) return -EINVAL;
    int err = settings_save_one(ASSIGN_KEY, data, len);
    if (err) return err;
    apply_assignment(data);
    notify_mode();
    return 0;
}

void m2r_assignment_read(uint8_t *out) {
    k_spinlock_key_t key = k_spin_lock(&layout_lock);
    memcpy(out, assignment, sizeof(assignment));
    k_spin_unlock(&layout_lock, key);
}

/* ZMK encodes the HID page and modifiers above the usage. Only plain letters match. */
static void remap_letter(uint32_t *code) {
    if (*code < A || *code > Z) return;
    k_spinlock_key_t key = k_spin_lock(&layout_lock);
    if (m2r_mode() == 2) *code = A + (assignment[1 + *code - A] - 'A');
    k_spin_unlock(&layout_lock, key);
}

struct held_binding {
    struct zmk_behavior_binding binding;
    uint8_t layer;
};

/* Reserve a virtual position for a user-defined combo. */
static struct held_binding held[POSITION_COUNT + 1];

/* Only the switch needs a timer. A single tap is replayed once, a long press
 * goes down at the deadline and stays down until the physical release. */
static K_MUTEX_DEFINE(click_lock);
static enum { CLICK_IDLE, CLICK_DOWN, WAIT_SECOND, FORWARDED, DOUBLE_DOWN } click;
static struct zmk_behavior_binding switch_binding;
static struct zmk_behavior_binding_event switch_event;
static int64_t deadline;

static void forward_single(void) {
    bool released = click == WAIT_SECOND;
    click = released ? CLICK_IDLE : FORWARDED;
    if (released) {
        /* A delayed tap must not look like a hold to a Studio-assigned &lt. */
        switch_event.timestamp = k_uptime_get();
    }
    zmk_behavior_invoke_binding(&switch_binding, switch_event, true);
    if (released) {
        zmk_behavior_invoke_binding(&switch_binding, switch_event, false);
    }
}

static void click_timeout(struct k_work *work) {
    k_mutex_lock(&click_lock, K_FOREVER);
    /* A previously queued timeout can race a new first click. */
    if ((click == CLICK_DOWN || click == WAIT_SECOND) && k_uptime_get() >= deadline) {
        forward_single();
    }
    k_mutex_unlock(&click_lock);
}
static K_WORK_DELAYABLE_DEFINE(click_work, click_timeout);

static int encoder_switch(struct zmk_behavior_binding binding,
                          struct zmk_behavior_binding_event event, bool pressed) {
    k_mutex_lock(&click_lock, K_FOREVER);
    int64_t now = k_uptime_get();
    if (pressed && click == WAIT_SECOND && now >= deadline) {
        forward_single();
    }
    if (pressed && click == WAIT_SECOND) {
        click = DOUBLE_DOWN;
        k_work_cancel_delayable(&click_work);
        k_spinlock_key_t key = k_spin_lock(&layout_lock);
        atomic_set(&mode, m2r_mode() ? 0 : assignment[0] + 1);
        k_spin_unlock(&layout_lock, key);
        notify_mode();
    } else if (pressed && click == CLICK_IDLE) {
        switch_binding = binding;
        switch_event = event;
        click = CLICK_DOWN;
        deadline = now + DOUBLE_MS;
        k_work_reschedule(&click_work, K_MSEC(DOUBLE_MS));
    } else if (!pressed && click == CLICK_DOWN) {
        click = WAIT_SECOND;
    } else if (!pressed && click == FORWARDED) {
        click = CLICK_IDLE;
        switch_event.timestamp = event.timestamp;
        zmk_behavior_invoke_binding(&switch_binding, switch_event, false);
    } else if (!pressed && click == DOUBLE_DOWN) {
        click = CLICK_IDLE;
    }
    k_mutex_unlock(&click_lock);
    return ZMK_BEHAVIOR_OPAQUE;
}

/* CMake redirects keymap/combos here, but not our calls to the original. */
int m2r_game_invoke_binding(const struct zmk_behavior_binding *src,
                            struct zmk_behavior_binding_event event, bool pressed) {
    struct zmk_behavior_binding binding = *src;
    uint32_t pos = event.position;
    bool desk = binding.behavior_dev && !strcmp(binding.behavior_dev, BEHAVIOR(lt_desk_gesture));
    if (pos >= POSITION_COUNT && !desk) {
        return zmk_behavior_invoke_binding(&binding, event, pressed);
    }

    /* On release, use the exact resolved press even if the mode, a higher
     * transparent layer, or a live Studio binding changed in the meantime. */
    struct held_binding *slot = &held[MIN(pos, POSITION_COUNT)];
    if (!pressed) {
        if (pos == ENCODER_POSITION) {
            return encoder_switch(binding, event, false);
        }
        if (slot->binding.behavior_dev) {
            binding = slot->binding;
            event.layer = slot->layer;
            slot->binding.behavior_dev = NULL;
        }
        return zmk_behavior_invoke_binding(&binding, event, false);
    }

    bool active = m2r_mode() == 1;
    /* Ignore overlays, including the dynamically assigned auto-mouse layer. */
    if (active && pos < POSITION_COUNT && event.layer != zmk_keymap_layer_default()) {
        return ZMK_BEHAVIOR_TRANSPARENT;
    }
    if (!binding.behavior_dev || !strcmp(binding.behavior_dev, BEHAVIOR(trans))) {
        /* Even a completely transparent switch still owns the gesture. */
        if (pos == ENCODER_POSITION && event.layer == zmk_keymap_layer_default()) {
            binding = (struct zmk_behavior_binding){.behavior_dev = BEHAVIOR(trans)};
            return encoder_switch(binding, event, true);
        }
        return ZMK_BEHAVIOR_TRANSPARENT;
    }
    if (m2r_mode() == 2 && pos < POSITION_COUNT && pos != ENCODER_POSITION &&
        event.layer == zmk_keymap_layer_default()) {
        if (!strcmp(binding.behavior_dev, BEHAVIOR(kp))) {
            remap_letter(&binding.param1);
        } else if (!strcmp(binding.behavior_dev, BEHAVIOR(mt)) ||
                   !strcmp(binding.behavior_dev, BEHAVIOR(lt))) {
            remap_letter(&binding.param2);
        }
    }
    /* Stock A is Ctrl/A. Movement keys must repeat, not become modifiers. */
    bool movement = !strcmp(binding.behavior_dev, BEHAVIOR(mt)) &&
        (src->param2 == W || src->param2 == A || src->param2 == S || src->param2 == D);
    if (active && (desk || movement || !strcmp(binding.behavior_dev, BEHAVIOR(lt)))) {
        /* Match behavior identity, not stock positions. &mt (including both
         * Shift keys) is deliberately left to ZMK's hold-tap resolver. */
        binding = (struct zmk_behavior_binding){
            .behavior_dev = desk ? BEHAVIOR(os_app_switch) : BEHAVIOR(kp),
            .param1 = src->param2,
        };
    }
    if (pos == ENCODER_POSITION) {
        return encoder_switch(binding, event, true);
    }
    int ret = zmk_behavior_invoke_binding(&binding, event, true);
    if (ret == ZMK_BEHAVIOR_OPAQUE) {
        *slot = (struct held_binding){.binding = binding, .layer = event.layer};
    }
    return ret;
}
