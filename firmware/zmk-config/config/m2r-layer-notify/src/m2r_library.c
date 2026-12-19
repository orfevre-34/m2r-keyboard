// SPDX-License-Identifier: MIT
#include <zephyr/kernel.h>
#include <zephyr/bluetooth/gatt.h>
#include <zephyr/settings/settings.h>
#include <zephyr/sys/byteorder.h>
#include <drivers/behavior.h>
#include <zmk/behavior.h>
#include <zmk/events/keycode_state_changed.h>

#define KEY "m2r/library"
#define CAPACITY 512
#define MAX_STEPS 100
// v1, LE32 revision, five length-prefixed labels, then zero or more
// [slot, name length, name, LE16 wait, LE16 tap, count, LE32 usages...].
static uint8_t active[CAPACITY] = {1}, staging[CAPACITY];
static size_t size = 10, received;
static uint32_t transaction;
static uint16_t slots[9];
static K_MUTEX_DEFINE(lock);

static bool parse(const uint8_t *data, size_t len, uint16_t *index) {
    if (len < 10 || data[0] != 1 || !sys_get_le32(data + 1)) return false;
    size_t p = 5;
    for (int i = 0; i < 5; i++) {
        if (p >= len) return false;
        p += 1 + data[p];
    }
    while (p < len) {
        uint8_t slot = data[p++];
        if (!slot || slot > 8 || index[slot] || p >= len) return false;
        p += 1 + data[p];
        if (p + 5 > len) return false;
        index[slot] = p;
        if (sys_get_le16(data+p) > 500 || sys_get_le16(data+p+2) > 500) return false;
        uint8_t count = data[p+4];
        p += 5;
        if (count > MAX_STEPS || p + 4 * count > len) return false;
        for (int j = 0; j < count; j++, p += 4) {
            if (data[p+2] != 7 && data[p+2] != 12) return false;
        }
    }
    return p == len;
}

static int load(const char *name, size_t len, settings_read_cb read, void *arg) {
    uint16_t index[9] = {0};
    if (len > CAPACITY || read(arg, staging, len) != len || !parse(staging, len, index))
        return -EINVAL;
    memcpy(active, staging, len);
    memcpy(slots, index, sizeof(slots));
    size = len;
    return 0;
}
SETTINGS_STATIC_HANDLER_DEFINE(m2r_library, KEY, NULL, load, NULL, NULL);

ssize_t library_read(struct bt_conn *conn, const struct bt_gatt_attr *attr, void *buf,
                     uint16_t len, uint16_t offset) {
    k_mutex_lock(&lock, K_FOREVER);
    ssize_t result = bt_gatt_attr_read(conn, attr, buf, len, offset, active, size);
    k_mutex_unlock(&lock);
    return result;
}

// ATT writes: transaction ID, LE16 sequential offset, payload. Empty payload commits.
static bool append(const uint8_t *buf, size_t len) {
    if (len < 6) return false;
    uint32_t id = sys_get_le32(buf);
    size_t pos = sys_get_le16(buf+4);
    if (!pos) {
        transaction = id;
        received = 0;
    }
    if (!id || id != transaction || pos != received || pos + len - 6 > CAPACITY) return false;
    if (len > 6) {
        memcpy(staging + pos, buf + 6, len - 6);
        received += len - 6;
        return true;
    }
    transaction = 0;
    uint16_t index[9] = {0};
    if (!parse(staging, received, index) ||
        sys_get_le32(staging+1) != sys_get_le32(active+1) + 1 ||
        settings_save_one(KEY, staging, received)) return false;
    memcpy(active, staging, received);
    memcpy(slots, index, sizeof(slots));
    size = received;
    return true;
}

ssize_t library_write(struct bt_conn *conn, const struct bt_gatt_attr *attr, const void *buf,
                      uint16_t len, uint16_t offset, uint8_t flags) {
    k_mutex_lock(&lock, K_FOREVER);
    bool ok = !offset && append(buf, len);
    k_mutex_unlock(&lock);
    return ok ? len : BT_GATT_ERR(BT_ATT_ERR_UNLIKELY);
}

// Snapshot playback so a concurrent edit cannot change a pending key release.
static uint8_t sequence[MAX_STEPS * 4], step, count;
static uint16_t wait_ms, tap_ms;
static bool down;
static atomic_t playing;
static void tick(struct k_work *work);
static K_WORK_DELAYABLE_DEFINE(play, tick);
static void tick(struct k_work *work) {
    down = !down;
    raise_zmk_keycode_state_changed_from_encoded(sys_get_le32(sequence + step*4), down,
                                                 k_uptime_get());
    if (!down && ++step == count) {
        atomic_clear(&playing);
        return;
    }
    k_work_reschedule(&play, K_MSEC(down ? tap_ms : wait_ms));
}

static int press(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    const struct device *dev = zmk_behavior_get_binding(binding->behavior_dev);
    uint8_t slot = *(const uint8_t *)dev->config;
    if (slot > 8 || !atomic_cas(&playing, 0, 1)) return 0;
    k_mutex_lock(&lock, K_FOREVER);
    const uint8_t *p = active + slots[slot];
    count = slots[slot] ? p[4] : 0;
    if (count) {
        wait_ms = sys_get_le16(p);
        tap_ms = sys_get_le16(p+2);
        memcpy(sequence, p+5, count*4);
        step = 0;
        k_work_reschedule(&play, K_NO_WAIT);
    } else {
        atomic_clear(&playing);
    }
    k_mutex_unlock(&lock);
    return 0;
}
static int release(struct zmk_behavior_binding *binding, struct zmk_behavior_binding_event event) {
    return 0;
}
static const struct behavior_driver_api api = {
    .binding_pressed = press,
    .binding_released = release,
#if IS_ENABLED(CONFIG_ZMK_BEHAVIOR_METADATA)
    // The slot is a DT property. Studio must validate a zero-argument binding.
    .get_parameter_metadata = zmk_behavior_get_empty_param_metadata,
#endif
};
#define DT_DRV_COMPAT m2r_behavior_live_macro
#define INSTANCE(n) static const uint8_t slot_##n = DT_INST_PROP(n, slot); \
    BEHAVIOR_DT_INST_DEFINE(n, NULL, NULL, NULL, &slot_##n, POST_KERNEL, \
                            CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &api);
DT_INST_FOREACH_STATUS_OKAY(INSTANCE)
