/*
 * M2R トラックボール感度 (カーソル CPI・スクロール倍率) の BLE ライブ制御モジュール。
 *
 * 機能:
 *   1. m2r,input-processor-cursor-scale: INPUT_REL_X / Y を「実効 CPI / センサー CPI」倍にします。
 *   2. m2r,input-processor-scroll-scale: INPUT_REL_WHEEL / HWHEEL を mul / div 倍にします。
 *   3. BLE (7d2e0004 の追加ペイロードと Write 0x06〜0x08) からの即時変更、NVS ("m2r/tb") への保存と削除。
 *
 * ライブ値がなければ、プロセッサの引数 (DT の既定値) を使います。
 * 設定は BT スレッドから書かれ、input スレッドから読まれるため、X/Y の組と mul/div の組は
 * それぞれ atomic_t 1 個に詰めます。端数は input スレッドだけが書く static に持ち、
 * 設定の世代 (cfg_gen) が変わったことを input スレッド側で見つけて 0 に戻します。
 */

#include <errno.h>
#include <string.h>

#include <zephyr/device.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/atomic.h>
#include <zephyr/sys/byteorder.h>
#if IS_ENABLED(CONFIG_SETTINGS)
#include <zephyr/settings/settings.h>
#endif

#include <drivers/input_processor.h>

#include "m2r_trackball.h"

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

#if IS_ENABLED(CONFIG_ZMK_POINTING)

#define TB_SETTINGS_KEY "m2r/tb"
#define TB_SETTINGS_VERSION 1

#define TB_SENSOR_NODE DT_NODELABEL(trackball)
#define TB_LISTENER_NODE DT_NODELABEL(trackball_listener)
#define TB_CURSOR_NODE DT_NODELABEL(zip_m2r_cursor_scale)
#define TB_SCROLL_NODE DT_NODELABEL(zip_m2r_scroll_scale)

#define TB_HAS_SENSOR                                                                              \
    (DT_NODE_HAS_STATUS(TB_SENSOR_NODE, okay) && DT_NODE_HAS_PROP(TB_SENSOR_NODE, cpi))

/* センサー CPI (DT の trackball ノードの cpi)。ノードがなければ 0 (倍率を掛けず素通し) */
#if TB_HAS_SENSOR
#define TB_SENSOR_CPI DT_PROP(TB_SENSOR_NODE, cpi)
#else
#define TB_SENSOR_CPI 0
#endif

/* BLE から読み書きできる構成かどうか (センサー・リスナー・両プロセッサのノードがそろっている) */
#define TB_ENABLED                                                                                 \
    (TB_HAS_SENSOR && DT_NODE_HAS_STATUS(TB_LISTENER_NODE, okay) &&                                \
     DT_NODE_HAS_STATUS(TB_CURSOR_NODE, okay) && DT_NODE_HAS_STATUS(TB_SCROLL_NODE, okay))

/* 設定の世代。BT スレッドが設定を変えるたびに増え、input スレッドが端数を 0 に戻す合図に使う */
static atomic_t cfg_gen;
/* X/Y の組: (y << 16) | x。0 は「上書きなし (DT の既定値)」 */
static atomic_t live_xy;
/* mul/div の組: (div << 8) | mul。0 は「上書きなし (DT の既定値)」 */
static atomic_t live_sc;

static inline uint32_t pack_xy(uint32_t x, uint32_t y) { return (y << 16) | x; }
static inline uint32_t pack_sc(uint32_t mul, uint32_t div) { return (div << 8) | mul; }

/* value * num / den を端数込みで計算する (int32 で計算し、端数は *rem に残す) */
static int32_t scale_with_remainder(int32_t value, int32_t num, int32_t den, int32_t *rem) {
    int32_t total = value * num + *rem;
    int32_t scaled = total / den;
    *rem = total - scaled * den;
    return scaled;
}

static int32_t clamp_i16(int32_t v) {
    if (v > INT16_MAX) {
        return INT16_MAX;
    }
    if (v < INT16_MIN) {
        return INT16_MIN;
    }
    return v;
}

/* ---------- Input Processor: m2r,input-processor-cursor-scale ---------- */

static int32_t cursor_rem_x;
static int32_t cursor_rem_y;
static uint32_t cursor_seen_gen;

static int m2r_cursor_scale_handle_event(const struct device *dev, struct input_event *event,
                                         uint32_t param1, uint32_t param2,
                                         struct zmk_input_processor_state *state) {
    ARG_UNUSED(dev);
    ARG_UNUSED(state);

    if (event->type != INPUT_EV_REL || (event->code != INPUT_REL_X && event->code != INPUT_REL_Y) ||
        TB_SENSOR_CPI == 0) {
        return ZMK_INPUT_PROC_CONTINUE;
    }

    uint32_t gen = (uint32_t)atomic_get(&cfg_gen);
    uint32_t xy = (uint32_t)atomic_get(&live_xy);
    if (gen != cursor_seen_gen) {
        cursor_rem_x = 0;
        cursor_rem_y = 0;
        cursor_seen_gen = gen;
    }

    bool is_x = event->code == INPUT_REL_X;
    uint32_t effective = xy != 0 ? (is_x ? (xy & 0xFFFF) : (xy >> 16)) : (is_x ? param1 : param2);
    if (effective == 0) {
        return ZMK_INPUT_PROC_CONTINUE;
    }

    int32_t scaled = scale_with_remainder(event->value, (int32_t)effective, TB_SENSOR_CPI,
                                          is_x ? &cursor_rem_x : &cursor_rem_y);
    event->value = clamp_i16(scaled);
    return ZMK_INPUT_PROC_CONTINUE;
}

static struct zmk_input_processor_driver_api m2r_cursor_scale_driver_api = {
    .handle_event = m2r_cursor_scale_handle_event,
};

#define DT_DRV_COMPAT m2r_input_processor_cursor_scale
#define M2R_CURSOR_SCALE_INST(n)                                                                   \
    DEVICE_DT_INST_DEFINE(n, NULL, NULL, NULL, NULL, POST_KERNEL,                                  \
                          CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &m2r_cursor_scale_driver_api);
DT_INST_FOREACH_STATUS_OKAY(M2R_CURSOR_SCALE_INST)
#undef DT_DRV_COMPAT

/* ---------- Input Processor: m2r,input-processor-scroll-scale ---------- */

static int32_t scroll_rem_v;
static int32_t scroll_rem_h;
static uint32_t scroll_seen_gen;

static int m2r_scroll_scale_handle_event(const struct device *dev, struct input_event *event,
                                         uint32_t param1, uint32_t param2,
                                         struct zmk_input_processor_state *state) {
    ARG_UNUSED(dev);
    ARG_UNUSED(state);

    if (event->type != INPUT_EV_REL ||
        (event->code != INPUT_REL_WHEEL && event->code != INPUT_REL_HWHEEL)) {
        return ZMK_INPUT_PROC_CONTINUE;
    }

    uint32_t gen = (uint32_t)atomic_get(&cfg_gen);
    uint32_t sc = (uint32_t)atomic_get(&live_sc);
    if (gen != scroll_seen_gen) {
        scroll_rem_v = 0;
        scroll_rem_h = 0;
        scroll_seen_gen = gen;
    }

    uint32_t mul = sc != 0 ? (sc & 0xFF) : param1;
    uint32_t div = sc != 0 ? (sc >> 8) : param2;
    if (mul == 0 || div == 0) {
        return ZMK_INPUT_PROC_CONTINUE;
    }

    int32_t scaled = scale_with_remainder(event->value, (int32_t)mul, (int32_t)div,
                                          event->code == INPUT_REL_WHEEL ? &scroll_rem_v
                                                                         : &scroll_rem_h);
    event->value = clamp_i16(scaled);
    return ZMK_INPUT_PROC_CONTINUE;
}

static struct zmk_input_processor_driver_api m2r_scroll_scale_driver_api = {
    .handle_event = m2r_scroll_scale_handle_event,
};

#define DT_DRV_COMPAT m2r_input_processor_scroll_scale
#define M2R_SCROLL_SCALE_INST(n)                                                                   \
    DEVICE_DT_INST_DEFINE(n, NULL, NULL, NULL, NULL, POST_KERNEL,                                  \
                          CONFIG_KERNEL_INIT_PRIORITY_DEFAULT, &m2r_scroll_scale_driver_api);
DT_INST_FOREACH_STATUS_OKAY(M2R_SCROLL_SCALE_INST)
#undef DT_DRV_COMPAT

#if TB_ENABLED

/*
 * DT の既定値: trackball_listener の input-processors (リスナー直下と、scroller などの子ノード) から、
 * 該当プロセッサを指す要素の引数を取り出します。該当する要素の和を取るので、該当なしなら 0 になります。
 * 引数を持たないプロセッサ (zip_xy_to_scroll_mapper など) は DT_PHA_HAS_CELL_AT_IDX で除きます。
 * DT_SAME_NODE は整数式なので COND_CODE_1 には使わず、定数式の条件演算子で選びます。
 */
#define TB_ELEM_PARAM(node, prop, idx, target, cell)                                               \
    (DT_SAME_NODE(DT_PHANDLE_BY_IDX(node, prop, idx), target)                                      \
         ? COND_CODE_1(DT_PHA_HAS_CELL_AT_IDX(node, prop, idx, cell),                              \
                       (DT_PHA_BY_IDX(node, prop, idx, cell)), (0))                                \
         : 0)

#define TB_CURSOR_X_ELEM(node, prop, idx) +TB_ELEM_PARAM(node, prop, idx, TB_CURSOR_NODE, param1)
#define TB_CURSOR_Y_ELEM(node, prop, idx) +TB_ELEM_PARAM(node, prop, idx, TB_CURSOR_NODE, param2)
#define TB_SCROLL_MUL_ELEM(node, prop, idx) +TB_ELEM_PARAM(node, prop, idx, TB_SCROLL_NODE, param1)
#define TB_SCROLL_DIV_ELEM(node, prop, idx) +TB_ELEM_PARAM(node, prop, idx, TB_SCROLL_NODE, param2)

#define TB_SCAN_NODE(node, elem_fn)                                                                \
    COND_CODE_1(DT_NODE_HAS_PROP(node, input_processors),                                          \
                (DT_FOREACH_PROP_ELEM(node, input_processors, elem_fn)), ())

#define TB_SCAN_ALL(elem_fn)                                                                       \
    (0 TB_SCAN_NODE(TB_LISTENER_NODE, elem_fn) DT_FOREACH_CHILD_VARGS(TB_LISTENER_NODE, TB_SCAN_NODE, \
                                                                       elem_fn))

#define TB_DEFAULT_X_RAW TB_SCAN_ALL(TB_CURSOR_X_ELEM)
#define TB_DEFAULT_Y_RAW TB_SCAN_ALL(TB_CURSOR_Y_ELEM)
#define TB_DEFAULT_MUL_RAW TB_SCAN_ALL(TB_SCROLL_MUL_ELEM)
#define TB_DEFAULT_DIV_RAW TB_SCAN_ALL(TB_SCROLL_DIV_ELEM)

/* 該当する要素がなければ、報告値はセンサー CPI (倍率 1)・スクロール 1/12 にする */
static uint16_t default_cpi_x(void) {
    uint32_t v = TB_DEFAULT_X_RAW;
    return v != 0 ? (uint16_t)MIN(v, UINT16_MAX) : (uint16_t)TB_SENSOR_CPI;
}

static uint16_t default_cpi_y(void) {
    uint32_t v = TB_DEFAULT_Y_RAW;
    return v != 0 ? (uint16_t)MIN(v, UINT16_MAX) : (uint16_t)TB_SENSOR_CPI;
}

static uint8_t default_scroll_mul(void) {
    uint32_t v = TB_DEFAULT_MUL_RAW;
    return v != 0 ? (uint8_t)MIN(v, UINT8_MAX) : 1;
}

static uint8_t default_scroll_div(void) {
    uint32_t v = TB_DEFAULT_DIV_RAW;
    return v != 0 ? (uint8_t)MIN(v, UINT8_MAX) : 12;
}

/* 未保存 (RAM の値が NVS と異なる) */
static atomic_t tb_dirty;
static atomic_t pending_op;
static struct k_work_delayable persist_work;

/* NVS "m2r/tb" の保存形式。version 付きで、読み込み時に範囲を検査する */
struct tb_persisted {
    uint8_t version;
    uint8_t reserved;
    uint16_t cpi_x;
    uint16_t cpi_y;
    uint8_t scroll_mul;
    uint8_t scroll_div;
};
BUILD_ASSERT(sizeof(struct tb_persisted) == 8, "m2r/tb layout must not change");

static bool values_in_range(uint32_t x, uint32_t y, uint32_t mul, uint32_t div) {
    return x >= M2R_TB_CPI_MIN && x <= M2R_TB_CPI_MAX && y >= M2R_TB_CPI_MIN &&
           y <= M2R_TB_CPI_MAX && mul >= M2R_TB_SCROLL_MUL_MIN && mul <= M2R_TB_SCROLL_MUL_MAX &&
           div >= M2R_TB_SCROLL_DIV_MIN && div <= M2R_TB_SCROLL_DIV_MAX;
}

static void persist_work_cb(struct k_work *work) {
    ARG_UNUSED(work);

    uint32_t op = (uint32_t)atomic_set(&pending_op, 0);

#if IS_ENABLED(CONFIG_SETTINGS)
    if (op == M2R_TB_CMD_SAVE) {
        uint32_t gen = (uint32_t)atomic_get(&cfg_gen);
        uint32_t xy = (uint32_t)atomic_get(&live_xy);
        uint32_t sc = (uint32_t)atomic_get(&live_sc);
        if (xy == 0 || sc == 0) {
            return;
        }
        struct tb_persisted snapshot = {
            .version = TB_SETTINGS_VERSION,
            .cpi_x = (uint16_t)(xy & 0xFFFF),
            .cpi_y = (uint16_t)(xy >> 16),
            .scroll_mul = (uint8_t)(sc & 0xFF),
            .scroll_div = (uint8_t)(sc >> 8),
        };
        int err = settings_save_one(TB_SETTINGS_KEY, &snapshot, sizeof(snapshot));
        if (err == 0) {
            /* 保存中に値が変わっていたら、未保存のまま残す */
            if ((uint32_t)atomic_get(&cfg_gen) == gen) {
                atomic_set(&tb_dirty, 0);
            }
            LOG_INF("Saved M2R trackball settings to NVS");
        } else {
            LOG_ERR("Failed to save M2R trackball settings: %d", err);
        }
    } else if (op == M2R_TB_CMD_RESET) {
        int err = settings_delete(TB_SETTINGS_KEY);
        if (err == 0 || err == -ENOENT) {
            LOG_INF("Reset M2R trackball settings in NVS");
        } else {
            LOG_ERR("Failed to delete M2R trackball settings: %d", err);
        }
    }
#else
    ARG_UNUSED(op);
#endif
}

#if IS_ENABLED(CONFIG_SETTINGS)
static int m2r_tb_settings_set(const char *name, size_t len, settings_read_cb read_cb,
                               void *cb_arg) {
    ARG_UNUSED(name);

    struct tb_persisted loaded;
    if (len != sizeof(loaded)) {
        LOG_WRN("Ignoring M2R trackball settings with unexpected length: %u", (unsigned)len);
        return -EINVAL;
    }
    if (read_cb(cb_arg, &loaded, sizeof(loaded)) != sizeof(loaded)) {
        return -EIO;
    }
    if (loaded.version != TB_SETTINGS_VERSION ||
        !values_in_range(loaded.cpi_x, loaded.cpi_y, loaded.scroll_mul, loaded.scroll_div)) {
        LOG_WRN("Ignoring M2R trackball settings with invalid values");
        return -EINVAL;
    }

    atomic_set(&live_xy, (atomic_val_t)pack_xy(loaded.cpi_x, loaded.cpi_y));
    atomic_set(&live_sc, (atomic_val_t)pack_sc(loaded.scroll_mul, loaded.scroll_div));
    atomic_inc(&cfg_gen);
    atomic_set(&tb_dirty, 0);
    LOG_INF("Loaded M2R trackball settings from NVS (x=%u, y=%u, scroll=%u/%u)", loaded.cpi_x,
            loaded.cpi_y, loaded.scroll_mul, loaded.scroll_div);
    return 0;
}

SETTINGS_STATIC_HANDLER_DEFINE(m2r_tb, TB_SETTINGS_KEY, NULL, m2r_tb_settings_set, NULL, NULL);
#endif

static int m2r_trackball_sys_init(void) {
    k_work_init_delayable(&persist_work, persist_work_cb);
    return 0;
}

SYS_INIT(m2r_trackball_sys_init, POST_KERNEL, CONFIG_KERNEL_INIT_PRIORITY_OBJECTS);

size_t m2r_trackball_serialize(uint8_t *buf, size_t max_len) {
    if (max_len < M2R_TB_READ_SIZE) {
        return 0;
    }

    uint32_t xy = (uint32_t)atomic_get(&live_xy);
    uint32_t sc = (uint32_t)atomic_get(&live_sc);
    uint16_t x = xy != 0 ? (uint16_t)(xy & 0xFFFF) : default_cpi_x();
    uint16_t y = xy != 0 ? (uint16_t)(xy >> 16) : default_cpi_y();
    uint8_t mul = sc != 0 ? (uint8_t)(sc & 0xFF) : default_scroll_mul();
    uint8_t div = sc != 0 ? (uint8_t)(sc >> 8) : default_scroll_div();

    uint8_t flags = 0;
    if (atomic_get(&tb_dirty)) {
        flags |= M2R_TB_FLAG_DIRTY;
    }
    if (xy != 0 || sc != 0) {
        flags |= M2R_TB_FLAG_OVERRIDDEN;
    }

    buf[0] = M2R_TB_READ_ID;
    buf[1] = flags;
    sys_put_le16((uint16_t)TB_SENSOR_CPI, &buf[2]);
    sys_put_le16(x, &buf[4]);
    sys_put_le16(y, &buf[6]);
    buf[8] = mul;
    buf[9] = div;
    buf[10] = 0;
    buf[11] = 0;
    return M2R_TB_READ_SIZE;
}

int m2r_trackball_handle_write(const uint8_t *data, size_t len) {
    if (!data || len < 1) {
        return -EINVAL;
    }

    switch (data[0]) {
    case M2R_TB_CMD_SET: {
        if (len != 7) {
            return -EINVAL;
        }
        uint32_t x = sys_get_le16(&data[1]);
        uint32_t y = sys_get_le16(&data[3]);
        uint32_t mul = data[5];
        uint32_t div = data[6];
        if (!values_in_range(x, y, mul, div)) {
            return -EDOM;
        }
        atomic_set(&live_xy, (atomic_val_t)pack_xy(x, y));
        atomic_set(&live_sc, (atomic_val_t)pack_sc(mul, div));
        atomic_inc(&cfg_gen);
        atomic_set(&tb_dirty, 1);
        return 0;
    }

    case M2R_TB_CMD_SAVE:
        if (len != 1) {
            return -EINVAL;
        }
        if ((uint32_t)atomic_get(&live_xy) == 0 || (uint32_t)atomic_get(&live_sc) == 0) {
            /* 上書きがなければ保存するものがない */
            return 0;
        }
        atomic_set(&pending_op, M2R_TB_CMD_SAVE);
        k_work_reschedule(&persist_work, K_MSEC(50));
        return 0;

    case M2R_TB_CMD_RESET:
        if (len != 1) {
            return -EINVAL;
        }
        atomic_set(&live_xy, 0);
        atomic_set(&live_sc, 0);
        atomic_inc(&cfg_gen);
        atomic_set(&tb_dirty, 0);
        atomic_set(&pending_op, M2R_TB_CMD_RESET);
        k_work_reschedule(&persist_work, K_MSEC(50));
        return 0;

    default:
        return -ENOTSUP;
    }
}

#else /* !TB_ENABLED: DT のノードがない構成では BLE からの読み書きに対応しない */

size_t m2r_trackball_serialize(uint8_t *buf, size_t max_len) {
    ARG_UNUSED(buf);
    ARG_UNUSED(max_len);
    return 0;
}

int m2r_trackball_handle_write(const uint8_t *data, size_t len) {
    ARG_UNUSED(data);
    ARG_UNUSED(len);
    return -ENOTSUP;
}

#endif /* TB_ENABLED */

#else /* !CONFIG_ZMK_POINTING */

size_t m2r_trackball_serialize(uint8_t *buf, size_t max_len) {
    ARG_UNUSED(buf);
    ARG_UNUSED(max_len);
    return 0;
}

int m2r_trackball_handle_write(const uint8_t *data, size_t len) {
    ARG_UNUSED(data);
    ARG_UNUSED(len);
    return -ENOTSUP;
}

#endif /* CONFIG_ZMK_POINTING */
