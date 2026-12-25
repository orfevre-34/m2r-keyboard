/*
 * M2R トラックボール感度 (カーソル CPI・スクロール倍率) の BLE ライブ制御モジュール。
 *
 * 機能:
 *   1. m2r,input-processor-cursor-scale: INPUT_REL_X / Y を「実効 CPI / センサー CPI」倍にします。
 *   2. m2r,input-processor-scroll-scale: INPUT_REL_WHEEL / HWHEEL を mul / div 倍にします。
 *   3. BLE (7d2e0004 の追加ペイロードと Write 0x06〜0x09) からの即時変更、NVS ("m2r/tb" と
 *      "m2r/tbp") への保存と削除。
 *   4. 精密モード: 指定レイヤー (id のビットマスク) のどれかが有効な間、カーソルの移動量を
 *      percent / 100 倍します。CPI の倍率を掛けた後の 2 段目として計算します。
 *   5. 動き出しの速さ: PMW3610 の待機中 (REST1〜3) のサンプル時間に上限を付けます。
 *      センサーへの書き込みは SPI を使うため、システムワークキューから行います。
 *   6. PMW3610 の初期化の監視: 電源投入直後に初期化が失敗したとき、または設定が消えたときに
 *      初期化をやり直します。ドライバは 1 回の失敗で初期化を中止し、再試行しません。
 *
 * ライブ値がなければ、プロセッサの引数 (DT の既定値) を使います。
 * 設定は BT スレッドから書かれ、input スレッドから読まれるため、X/Y の組と mul/div の組は
 * それぞれ atomic_t 1 個に詰めます。端数は input スレッドだけが書く static に持ち、
 * 設定の世代 (cfg_gen) が変わったことを input スレッド側で見つけて 0 に戻します。
 * 精密モードのマスクと倍率は 32 ビットのマスクに空きがないため別々の atomic_t に置きます。
 * 書き込み側は値を書いてから cfg_gen を増やすので、読み取りが途中の組み合わせを見ても
 * 影響は直後の 1 イベントに限られます (その後は世代の変化で端数を戻します)。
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

#include <zephyr/drivers/sensor.h>
#include <drivers/input_processor.h>
#include <zmk/keymap.h>

#include "m2r_trackball.h"

#if IS_ENABLED(CONFIG_PMW3610_ALT)
#include <pmw3610.h> /* zmk-pmw3610-driver の src/ (CMakeLists.txt でパスを追加) */
#endif

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

#if IS_ENABLED(CONFIG_ZMK_POINTING)

#define TB_SETTINGS_KEY "m2r/tb"
#define TB_SETTINGS_VERSION 1
/* 精密モードは別のキーに保存する ("m2r/tb" の保存形式は変えない。"m2r/tb/" の下にも置かない) */
#define TBP_SETTINGS_KEY "m2r/tbp"
#define TBP_SETTINGS_VERSION 1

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
/* 精密モード: 対象レイヤーのビットマスク (bit n = レイヤー id n。0 は無効) と倍率 (パーセント) */
static atomic_t prec_mask;
static atomic_t prec_percent = ATOMIC_INIT(M2R_TB_PREC_PERCENT_DEFAULT);
/* 動き出しの速さ: 待機中の確認間隔の上限の符号 (0=500 ms でビルド時の値のまま, 1=100, 2=40, 3=20) */
static atomic_t idle_code;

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
/* 精密モード (2 段目) の端数。X・Y 専用で、CPI 倍率の端数とは分ける */
static int32_t prec_rem_x;
static int32_t prec_rem_y;
/* 直前のイベントを処理した時点で、精密モードが有効だったか */
static bool prec_was_active;

/* マスクに含まれるレイヤー (id) のどれかが有効か。マスクが 0 のときは呼ばない */
static bool precision_layer_active(uint32_t mask) {
    for (uint32_t bits = mask; bits != 0; bits &= bits - 1) {
        if (zmk_keymap_layer_active((zmk_keymap_layer_id_t)__builtin_ctz(bits))) {
            return true;
        }
    }
    return false;
}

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
        prec_rem_x = 0;
        prec_rem_y = 0;
        cursor_seen_gen = gen;
    }

    bool is_x = event->code == INPUT_REL_X;
    int32_t value = event->value;

    /* 1 段目: 実効 CPI / センサー CPI */
    uint32_t effective = xy != 0 ? (is_x ? (xy & 0xFFFF) : (xy >> 16)) : (is_x ? param1 : param2);
    if (effective != 0) {
        value = clamp_i16(scale_with_remainder(value, (int32_t)effective, TB_SENSOR_CPI,
                                               is_x ? &cursor_rem_x : &cursor_rem_y));
    }

    /* 2 段目: 精密モード。マスクが 0 のときはレイヤーを問い合わせず、1 段目だけの結果になる */
    uint32_t pmask = (uint32_t)atomic_get(&prec_mask);
    bool active = pmask != 0 && precision_layer_active(pmask);
    if (active != prec_was_active) {
        prec_rem_x = 0;
        prec_rem_y = 0;
        prec_was_active = active;
    }
    if (active) {
        uint32_t percent = (uint32_t)atomic_get(&prec_percent);
        if (percent >= M2R_TB_PREC_PERCENT_MIN && percent <= M2R_TB_PREC_PERCENT_MAX) {
            value = clamp_i16(
                scale_with_remainder(value, (int32_t)percent, 100, is_x ? &prec_rem_x : &prec_rem_y));
        }
    }

    event->value = value;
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

/* ---------- 動き出しの速さ: PMW3610 の待機中のサンプル時間 ---------- */

#if IS_ENABLED(CONFIG_PMW3610_ALT)

/*
 * zmk-pmw3610-driver (44b4a76) の enum pmw3610_alt_attribute と同じ値。ドライバのヘッダーは
 * インクルードパスに含まれないため、ここに写す (attr_set は属性を 0 起点の値のまま switch する)。
 * 単位は ms で、sensor_value の val1 に入れる。サンプル時間の範囲は 10〜2550 ms (10 ms 単位に切り捨て)。
 */
#define PMW3610_ATTR_REST1_SAMPLE_TIME 4
#define PMW3610_ATTR_REST2_SAMPLE_TIME 5
#define PMW3610_ATTR_REST3_SAMPLE_TIME 6

/* 初期化の完了待ち (ドライバは準備前に -EBUSY を返す) の再試行。500 ms 間隔で最大 60 回 (約 30 秒) */
#define TB_IDLE_RETRY_MS 500
#define TB_IDLE_RETRY_MAX 60

static const uint16_t idle_cap_ms[M2R_TB_IDLE_CODE_MAX + 1] = {500, 100, 40, 20};

static atomic_t idle_tries;

static int idle_set_sample(const struct device *sensor, enum sensor_attribute attr, uint32_t ms) {
    struct sensor_value val = {.val1 = (int32_t)ms, .val2 = 0};
    return sensor_attr_set(sensor, SENSOR_CHAN_ALL, attr, &val);
}

/* システムワークキュー (ドライバの初期化・割り込み処理と同じ) で SPI を書く */
static void idle_apply_work_cb(struct k_work *work) {
    uint32_t code = (uint32_t)atomic_get(&idle_code);
    if (code > M2R_TB_IDLE_CODE_MAX) {
        return;
    }
    uint32_t cap = idle_cap_ms[code];
    const struct device *sensor = DEVICE_DT_GET(TB_SENSOR_NODE);

    int err = -EBUSY;
    if (device_is_ready(sensor)) {
        /* min(ビルド時の値, 上限)。500 ms のときはビルド時の値に戻る */
        err = idle_set_sample(sensor, (enum sensor_attribute)PMW3610_ATTR_REST1_SAMPLE_TIME,
                              MIN(CONFIG_PMW3610_ALT_REST1_SAMPLE_TIME_MS, cap));
        if (err == 0) {
            err = idle_set_sample(sensor, (enum sensor_attribute)PMW3610_ATTR_REST2_SAMPLE_TIME,
                                  MIN(CONFIG_PMW3610_ALT_REST2_SAMPLE_TIME_MS, cap));
        }
        if (err == 0) {
            err = idle_set_sample(sensor, (enum sensor_attribute)PMW3610_ATTR_REST3_SAMPLE_TIME,
                                  MIN(CONFIG_PMW3610_ALT_REST3_SAMPLE_TIME_MS, cap));
        }
    }

    if (err == 0) {
        LOG_INF("Applied M2R idle sample cap: %u ms", (unsigned)cap);
    } else if (err == -EBUSY) {
        if (atomic_inc(&idle_tries) < TB_IDLE_RETRY_MAX) {
            k_work_schedule(k_work_delayable_from_work(work), K_MSEC(TB_IDLE_RETRY_MS));
        } else {
            LOG_ERR("PMW3610 did not become ready; M2R idle sample cap not applied");
        }
    } else {
        LOG_ERR("Failed to apply M2R idle sample cap: %d", err);
    }
}

static K_WORK_DELAYABLE_DEFINE(idle_apply_work, idle_apply_work_cb);

/* 設定が変わった・NVS から読んだときに呼ぶ (BT スレッドや設定の読み込みから呼べる) */
static void idle_request_apply(void) {
    atomic_set(&idle_tries, 0);
    k_work_reschedule(&idle_apply_work, K_NO_WAIT);
}

/* ---------- PMW3610 の初期化の監視 ---------- */

/*
 * ドライバの初期化は非同期で、途中の 1 段階でも失敗すると中止したままになる。電源スイッチを
 * 入れた直後はセンサーの起動が間に合わずに失敗することがあり、MCU をリセットするまで
 * トラックボールが反応しない。そこで失敗を見つけたら最初の段階 (センサーのリセット) からやり直す。
 * 初期化の後もしばらくはレジスタを読み返し、電圧の低下などで設定が消えていればやり直す。
 *
 * ドライバの初期化・読み取りも同じシステムワークキューで動くため、pixart_data の操作は競合しない。
 */
#define TB_INIT_POLL_MS 500
#define TB_INIT_RETRY_DELAY_MS 100
/* この回数までは TB_INIT_POLL_MS ごとに試し、その後は間隔を延ばして続ける */
#define TB_INIT_FAST_RETRIES 20
#define TB_INIT_SLOW_POLL_MS 10000
/* 初期化後の確認。1 秒ごとに 10 回行い、2 回続けて一致しなければやり直す (最大 3 回) */
#define TB_VERIFY_INTERVAL_MS 1000
#define TB_VERIFY_COUNT 10
#define TB_VERIFY_MISMATCHES 2
#define TB_VERIFY_MAX_REINITS 3

/*
 * pmw3610_set_downshift_time が書く値。実行中には変えない 3 つを照合する。1 つだけでは、
 * 設定によってリセット後の初期値と同じになる (RUN は既定の 128 ms で初期値の 4 と一致する)。
 */
static const struct {
    uint8_t reg;
    uint8_t value;
} expected_regs[] = {
    {PMW3610_REG_RUN_DOWNSHIFT, CONFIG_PMW3610_ALT_RUN_DOWNSHIFT_TIME_MS / 32},
    {PMW3610_REG_REST1_DOWNSHIFT, CONFIG_PMW3610_ALT_REST1_DOWNSHIFT_TIME_MS /
                                      (16 * CONFIG_PMW3610_ALT_REST1_SAMPLE_TIME_MS)},
    {PMW3610_REG_REST2_DOWNSHIFT, CONFIG_PMW3610_ALT_REST2_DOWNSHIFT_TIME_MS /
                                      (128 * CONFIG_PMW3610_ALT_REST2_SAMPLE_TIME_MS)},
};

static uint32_t init_retries;
static uint8_t verify_done;
static uint8_t verify_mismatches;
static uint8_t verify_reinits;
static bool init_restarted;

static int sensor_read_reg(const struct device *sensor, uint8_t addr, uint8_t *value) {
    const struct pixart_config *cfg = sensor->config;
    const struct spi_buf tx_buf = {.buf = &addr, .len = sizeof(addr)};
    const struct spi_buf_set tx = {.buffers = &tx_buf, .count = 1};
    struct spi_buf rx_buf[] = {{.buf = NULL, .len = sizeof(addr)}, {.buf = value, .len = 1}};
    const struct spi_buf_set rx = {.buffers = rx_buf, .count = ARRAY_SIZE(rx_buf)};
    return spi_transceive_dt(&cfg->spi, &tx, &rx);
}

static bool sensor_config_intact(const struct device *sensor) {
    uint8_t value = 0;
    if (sensor_read_reg(sensor, PMW3610_REG_PRODUCT_ID, &value) != 0 ||
        value != PMW3610_PRODUCT_ID) {
        return false;
    }
    for (size_t i = 0; i < ARRAY_SIZE(expected_regs); i++) {
        if (sensor_read_reg(sensor, expected_regs[i].reg, &value) != 0 ||
            value != expected_regs[i].value) {
            return false;
        }
    }
    return true;
}

static void sensor_restart_init(const struct device *sensor) {
    struct pixart_data *data = sensor->data;
    const struct pixart_config *cfg = sensor->config;

    /* 完了時にドライバが割り込みを有効に戻す */
    gpio_pin_interrupt_configure_dt(&cfg->irq_gpio, GPIO_INT_DISABLE);
    k_work_cancel(&data->trigger_work);
    data->ready = false;
    data->err = 0;
    data->async_init_step = 0;
    data->dx = 0;
    data->dy = 0;
    data->sw_smart_flag = false;
    init_restarted = true;
    k_work_reschedule(&data->init_work, K_MSEC(TB_INIT_RETRY_DELAY_MS));
}

static void sensor_watch_work_cb(struct k_work *work) {
    struct k_work_delayable *dwork = k_work_delayable_from_work(work);
    const struct device *sensor = DEVICE_DT_GET(TB_SENSOR_NODE);
    struct pixart_data *data = sensor->data;

    if (!device_is_ready(sensor)) {
        LOG_ERR("PMW3610 device is not available");
        return;
    }

    if (!data->ready) {
        if (data->err != 0) {
            init_retries++;
            LOG_WRN("PMW3610 init failed in step %d (%d); retry %u", data->async_init_step,
                    data->err, (unsigned)init_retries);
            sensor_restart_init(sensor);
        }
        k_work_schedule(dwork, K_MSEC(init_retries <= TB_INIT_FAST_RETRIES ? TB_INIT_POLL_MS
                                                                           : TB_INIT_SLOW_POLL_MS));
        return;
    }

    if (init_restarted) {
        /* やり直しでビルド時の値に戻ったサンプル時間へ、保存済みの設定を適用し直す */
        init_restarted = false;
        if (atomic_get(&idle_code) != 0) {
            idle_request_apply();
        }
    }

    if (sensor_config_intact(sensor)) {
        verify_mismatches = 0;
    } else if (++verify_mismatches >= TB_VERIFY_MISMATCHES) {
        verify_mismatches = 0;
        if (verify_reinits >= TB_VERIFY_MAX_REINITS) {
            LOG_ERR("PMW3610 settings do not persist; giving up");
            return;
        }
        verify_reinits++;
        verify_done = 0;
        LOG_WRN("PMW3610 lost its settings; reinitializing");
        sensor_restart_init(sensor);
        k_work_schedule(dwork, K_MSEC(TB_INIT_POLL_MS));
        return;
    }

    if (++verify_done < TB_VERIFY_COUNT || verify_mismatches != 0) {
        k_work_schedule(dwork, K_MSEC(TB_VERIFY_INTERVAL_MS));
    }
}

static K_WORK_DELAYABLE_DEFINE(sensor_watch_work, sensor_watch_work_cb);

static int sensor_watch_init(void) {
    k_work_schedule(&sensor_watch_work, K_MSEC(TB_INIT_POLL_MS));
    return 0;
}

SYS_INIT(sensor_watch_init, APPLICATION, CONFIG_APPLICATION_INIT_PRIORITY);

#else /* !CONFIG_PMW3610_ALT: センサーへは書かない (値の保存と読み出しだけ行う) */

static void idle_request_apply(void) {}

#endif /* CONFIG_PMW3610_ALT */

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

/* NVS "m2r/tbp" (精密モード) の保存形式。version 付きで、読み込み時に範囲を検査する */
struct tbp_persisted {
    uint8_t version;
    uint8_t percent;
    uint8_t idle; /* 動き出しの速さの符号 (旧データの予約領域 = 0 は既定値と同じ) */
    uint8_t reserved;
    uint32_t mask;
};
BUILD_ASSERT(sizeof(struct tbp_persisted) == 8, "m2r/tbp layout must not change");

/* 倍率は 10〜100 %。マスクの bit0 (レイヤー 0 = 常に有効) は指定できない */
static bool precision_in_range(uint32_t percent, uint32_t mask) {
    return percent >= M2R_TB_PREC_PERCENT_MIN && percent <= M2R_TB_PREC_PERCENT_MAX &&
           (mask & 1U) == 0;
}

static bool precision_is_default(uint32_t percent, uint32_t mask, uint32_t idle) {
    return mask == 0 && percent == M2R_TB_PREC_PERCENT_DEFAULT && idle == 0;
}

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
        /* 世代を先に読む。書き込み側は値を書いてから世代を増やすので、保存中に値が変わっていれば
         * 保存後の世代が一致せず、未保存のまま残る */
        uint32_t gen = (uint32_t)atomic_get(&cfg_gen);
        uint32_t xy = (uint32_t)atomic_get(&live_xy);
        uint32_t sc = (uint32_t)atomic_get(&live_sc);
        uint32_t pmask = (uint32_t)atomic_get(&prec_mask);
        uint32_t ppercent = (uint32_t)atomic_get(&prec_percent);
        uint32_t pidle = (uint32_t)atomic_get(&idle_code);
        bool ok = true;

        /* 感度: 上書きがなければ保存するものがない */
        if (xy != 0 && sc != 0) {
            struct tb_persisted snapshot = {
                .version = TB_SETTINGS_VERSION,
                .cpi_x = (uint16_t)(xy & 0xFFFF),
                .cpi_y = (uint16_t)(xy >> 16),
                .scroll_mul = (uint8_t)(sc & 0xFF),
                .scroll_div = (uint8_t)(sc >> 8),
            };
            int err = settings_save_one(TB_SETTINGS_KEY, &snapshot, sizeof(snapshot));
            if (err == 0) {
                LOG_INF("Saved M2R trackball settings to NVS");
            } else {
                LOG_ERR("Failed to save M2R trackball settings: %d", err);
                ok = false;
            }
        }

        /* 精密モードと動き出しの速さ: すべて既定値なら保存済みのキーを消し、それ以外は保存する */
        if (precision_is_default(ppercent, pmask, pidle)) {
            int err = settings_delete(TBP_SETTINGS_KEY);
            if (err != 0 && err != -ENOENT) {
                LOG_ERR("Failed to delete M2R precision settings: %d", err);
                ok = false;
            }
        } else {
            struct tbp_persisted snapshot = {
                .version = TBP_SETTINGS_VERSION,
                .percent = (uint8_t)ppercent,
                .idle = (uint8_t)pidle,
                .mask = pmask,
            };
            int err = settings_save_one(TBP_SETTINGS_KEY, &snapshot, sizeof(snapshot));
            if (err == 0) {
                LOG_INF("Saved M2R precision settings to NVS");
            } else {
                LOG_ERR("Failed to save M2R precision settings: %d", err);
                ok = false;
            }
        }

        if (ok && (uint32_t)atomic_get(&cfg_gen) == gen) {
            atomic_set(&tb_dirty, 0);
        }
    } else if (op == M2R_TB_CMD_RESET) {
        int err = settings_delete(TB_SETTINGS_KEY);
        int err_p = settings_delete(TBP_SETTINGS_KEY);
        if ((err == 0 || err == -ENOENT) && (err_p == 0 || err_p == -ENOENT)) {
            LOG_INF("Reset M2R trackball settings in NVS");
        } else {
            LOG_ERR("Failed to delete M2R trackball settings: %d, %d", err, err_p);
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

static int m2r_tbp_settings_set(const char *name, size_t len, settings_read_cb read_cb,
                                void *cb_arg) {
    ARG_UNUSED(name);

    struct tbp_persisted loaded;
    if (len != sizeof(loaded)) {
        LOG_WRN("Ignoring M2R precision settings with unexpected length: %u", (unsigned)len);
        return -EINVAL;
    }
    if (read_cb(cb_arg, &loaded, sizeof(loaded)) != sizeof(loaded)) {
        return -EIO;
    }
    if (loaded.version != TBP_SETTINGS_VERSION || !precision_in_range(loaded.percent, loaded.mask) ||
        loaded.idle > M2R_TB_IDLE_CODE_MAX) {
        LOG_WRN("Ignoring M2R precision settings with invalid values");
        return -EINVAL;
    }

    atomic_set(&prec_percent, (atomic_val_t)loaded.percent);
    atomic_set(&prec_mask, (atomic_val_t)loaded.mask);
    atomic_set(&idle_code, (atomic_val_t)loaded.idle);
    atomic_inc(&cfg_gen);
    if (loaded.idle != 0) {
        /* センサーの初期化は非同期で 1 秒以上かかるため、準備ができるまで再試行する */
        idle_request_apply();
    }
    LOG_INF("Loaded M2R precision settings from NVS (percent=%u, mask=0x%08x, idle=%u)",
            loaded.percent, (unsigned)loaded.mask, loaded.idle);
    return 0;
}

SETTINGS_STATIC_HANDLER_DEFINE(m2r_tbp, TBP_SETTINGS_KEY, NULL, m2r_tbp_settings_set, NULL, NULL);
#endif

static int m2r_trackball_sys_init(void) {
    k_work_init_delayable(&persist_work, persist_work_cb);
    return 0;
}

SYS_INIT(m2r_trackball_sys_init, POST_KERNEL, CONFIG_KERNEL_INIT_PRIORITY_OBJECTS);

size_t m2r_trackball_serialize(uint8_t *buf, size_t max_len) {
    if (max_len < M2R_TB_READ_TOTAL_SIZE) {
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

    /* 0xB1 ブロックの直後に精密モードのブロック */
    uint8_t *prec = &buf[M2R_TB_READ_SIZE];
    prec[0] = M2R_TB_PREC_READ_ID;
    prec[1] = (uint8_t)atomic_get(&prec_percent);
    sys_put_le32((uint32_t)atomic_get(&prec_mask), &prec[2]);
    prec[6] = (uint8_t)atomic_get(&idle_code);
    prec[7] = 0;
    return M2R_TB_READ_TOTAL_SIZE;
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

    case M2R_TB_CMD_SET_PRECISION: {
        if (len != 6) {
            return -EINVAL;
        }
        uint32_t percent = data[1];
        uint32_t mask = sys_get_le32(&data[2]);
        if (!precision_in_range(percent, mask)) {
            return -EDOM;
        }
        atomic_set(&prec_percent, (atomic_val_t)percent);
        atomic_set(&prec_mask, (atomic_val_t)mask);
        atomic_inc(&cfg_gen);
        atomic_set(&tb_dirty, 1);
        return 0;
    }

    case M2R_TB_CMD_SET_IDLE: {
        if (len != 2) {
            return -EINVAL;
        }
        if (data[1] > M2R_TB_IDLE_CODE_MAX) {
            return -EDOM;
        }
        atomic_set(&idle_code, (atomic_val_t)data[1]);
        atomic_inc(&cfg_gen);
        atomic_set(&tb_dirty, 1);
        idle_request_apply();
        return 0;
    }

    case M2R_TB_CMD_SAVE:
        if (len != 1) {
            return -EINVAL;
        }
        /* 感度の上書きがなくても、精密モードの保存・削除があるため常に予約する */
        atomic_set(&pending_op, M2R_TB_CMD_SAVE);
        k_work_reschedule(&persist_work, K_MSEC(50));
        return 0;

    case M2R_TB_CMD_RESET:
        if (len != 1) {
            return -EINVAL;
        }
        atomic_set(&live_xy, 0);
        atomic_set(&live_sc, 0);
        atomic_set(&prec_percent, M2R_TB_PREC_PERCENT_DEFAULT);
        atomic_set(&prec_mask, 0);
        atomic_set(&idle_code, 0);
        atomic_inc(&cfg_gen);
        atomic_set(&tb_dirty, 0);
        idle_request_apply();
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
