/*
 * M2R カスタム BLE GATT サービス (レイヤー通知 + 出力モード / BT プロファイル管理)。
 *
 * Service UUID:          7d2e0000-4d32-5200-8000-00805f9b34fb
 * Layer Char UUID:       7d2e0001-4d32-5200-8000-00805f9b34fb (Read + Notify)
 *   1 byte: 現在の最上位アクティブレイヤー番号 (uint8_t)
 * Status Char UUID:      7d2e0002-4d32-5200-8000-00805f9b34fb (Read + Notify)
 *   Read (5 + N*8 bytes):
 *     [0] version (=1)
 *     [1] selected_transport  (0=None, 1=USB, 2=BLE)
 *     [2] preferred_transport (0=None, 1=USB, 2=BLE)
 *     [3] active_profile      (0..N-1)
 *     [4] profile_count       (N = ZMK_BLE_PROFILE_COUNT, 通常 5)
 *     [5 + i*8 .. +7] 各スロット:
 *       +0 flags (bit0=paired, bit1=connected, bit2=active)
 *       +1 addr_type
 *       +2..+7 BLE address (6 bytes, Zephyr bt_addr_t.val 順)
 *   Notify (5 + N bytes, MTU 23 でも 1 パケットで届く要約):
 *     [0..4] 上記と同じヘッダ
 *     [5 + i] 各スロットの flags
 * Control Char UUID:     7d2e0003-4d32-5200-8000-00805f9b34fb (Write)
 *   2 bytes: [opcode, arg]
 *     0x01: 出力モード設定 (arg: 0=USB, 1=BLE, 2=Toggle)
 *     0x02: BT プロファイル切替 (arg: 0..N-1)
 *     0x03: 指定 BT プロファイル削除 (arg: 0..N-1)
 *     0x04: 全 BT プロファイル削除 (arg: 0)
 *     0x05: Bluetooth でのファームウェア更新 (AdaDFU) のために再起動
 *           [0x05, 0=右 / 1=左, 'O', 'T', 'A', '!'] (6 bytes)。左が未接続なら書き込みエラー
 *     0x06: 2.4GHz ドングルへの接続に切り替え (arg: 1)。2.4GHz 対応の構成だけ
 * Encoder Char UUID:     7d2e0004-4d32-5200-8000-00805f9b34fb (Read + Write)
 *   Read (8 + L*10 bytes。トラックボール感度に対応する構成では、直後に 12 bytes 追加):
 *     [0] version (=1), [1] layer_count, [2..3] scroll_normal (LE), [4..5] scroll_fast (LE),
 *     [6] flags (bit0=dirty), [7] automouse (bit7=対応, bit6=有効, bit0-4=対象レイヤー),
 *     [8 + i*10..] 各レイヤー (mode, flags, cw_u32, ccw_u32)
 *     追加 12 bytes (位置は 8 + L*10):
 *       [0] 識別 (=0xB1), [1] flags (bit0=未保存, bit1=既定値を上書き中),
 *       [2..3] センサー CPI (LE), [4..5] 実効 X CPI (LE), [6..7] 実効 Y CPI (LE),
 *       [8] スクロール mul, [9] スクロール div, [10..11] 予約 (=0)
 *   Write:
 *     0x01: レイヤー設定 (12 bytes)
 *     0x02: スクロール速度設定 (5 bytes)
 *     0x03: NVS 永続保存 (1 byte)
 *     0x04: keymap 既定へリセット (1 byte)
 *     0x05: オートマウス有効/無効を保存 [0x05, enabled] (2 bytes)
 *     0x06: トラックボール感度を RAM へ反映 [0x06, x u16 LE, y u16 LE, mul, div] (7 bytes)
 *           範囲: x, y = 200〜3200、mul = 1〜16、div = 1〜64 (範囲外は書き込みエラー)
 *     0x07: トラックボール感度を NVS ("m2r/tb") へ保存 (1 byte)
 *     0x08: トラックボール感度の上書きを消して DT の既定値へ戻し、NVS から削除 (1 byte)
 * Host OS Char UUID:     7d2e0005-4d32-5200-8000-00805f9b34fb (Read + Write + Notify)
 *   Read / Notify (5 + N bytes):
 *     [0] version (=1)
 *     [1] active_os (0=Windows, 1=macOS)
 *     [2] flags (bit0=mac_invert_scroll)
 *     [3] usb_os (0=Auto/Win, 1=Windows, 2=macOS)
 *     [4] profile_count (N)
 *     [5 + i] 各 BT スロットの OS 設定 (0=Auto/Win, 1=Windows, 2=macOS)
 *     2.4GHz 対応の構成では、直後に 5 bytes 追加 (OS は 0=なし, 1=Windows, 2=macOS):
 *       [0] この起動がドングル接続か, [1] ドングル用の手動設定 (0=自動),
 *       [2] Console が通知した OS, [3] ドングルの推定, [4] 最後に判定できた OS
 *   Write:
 *     0x01: BT スロット OS 設定 [0x01, slot, os_val]
 *     0x02: USB OS 設定 [0x02, os_val]
 *     0x03: アクティブ接続先 OS 設定 [0x03, os_val]
 *     0x04: フラグ設定 [0x04, flags]
 *     0x05: ドングル用の OS 設定 [0x05, os_val] (2.4GHz 対応の構成だけ)
 *     0x06: ドングルを挿した PC の OS を通知 [0x06, os_val] (ドングル接続中だけ)
 */

#include <errno.h>
#include <string.h>

#include <zephyr/bluetooth/addr.h>
#include <zephyr/bluetooth/bluetooth.h>
#include <zephyr/bluetooth/conn.h>
#include <zephyr/bluetooth/gatt.h>
#include <zephyr/bluetooth/uuid.h>
#include <drivers/behavior.h>
#include <zephyr/kernel.h>
#include <zephyr/sys/byteorder.h>

#include <zmk/behavior.h>
#include <zmk/ble.h>
#include <zmk/endpoints.h>
#include <zmk/event_manager.h>
#include <zmk/events/ble_active_profile_changed.h>
#include <zmk/events/endpoint_changed.h>
#include <zmk/events/layer_state_changed.h>
#include <zmk/keymap.h>

#include "m2r_encoder.h"
#include "m2r_host_os.h"
#include "m2r_ota.h"

#define M2R_LAYER_SVC_UUID \
    BT_UUID_128_ENCODE(0x7d2e0000, 0x4d32, 0x5200, 0x8000, 0x00805f9b34fb)
#define M2R_LAYER_CHRC_UUID \
    BT_UUID_128_ENCODE(0x7d2e0001, 0x4d32, 0x5200, 0x8000, 0x00805f9b34fb)
#define M2R_STATUS_CHRC_UUID \
    BT_UUID_128_ENCODE(0x7d2e0002, 0x4d32, 0x5200, 0x8000, 0x00805f9b34fb)
#define M2R_CONTROL_CHRC_UUID \
    BT_UUID_128_ENCODE(0x7d2e0003, 0x4d32, 0x5200, 0x8000, 0x00805f9b34fb)
#define M2R_ENCODER_CHRC_UUID \
    BT_UUID_128_ENCODE(0x7d2e0004, 0x4d32, 0x5200, 0x8000, 0x00805f9b34fb)
#define M2R_HOST_OS_CHRC_UUID \
    BT_UUID_128_ENCODE(0x7d2e0005, 0x4d32, 0x5200, 0x8000, 0x00805f9b34fb)

#define M2R_LIBRARY_UUID BT_UUID_128_ENCODE(0x7d2e0006, 0x4d32, 0x5200, 0x8000, 0x00805f9b34fb)
extern ssize_t library_read(struct bt_conn *, const struct bt_gatt_attr *, void *, uint16_t, uint16_t);
extern ssize_t library_write(struct bt_conn *, const struct bt_gatt_attr *, const void *, uint16_t, uint16_t, uint8_t);

#define M2R_STATUS_VERSION 1
#define M2R_MAX_PROFILES 8
#define M2R_STATUS_FULL_BUF_SIZE (5 + M2R_MAX_PROFILES * 8)
#define M2R_STATUS_NOTIFY_BUF_SIZE (5 + M2R_MAX_PROFILES)

#define M2R_CMD_SET_OUTPUT 0x01
#define M2R_CMD_SELECT_PROFILE 0x02
#define M2R_CMD_CLEAR_PROFILE 0x03
#define M2R_CMD_CLEAR_ALL 0x04
#define M2R_CMD_OTA 0x05
#define M2R_CMD_USE_DONGLE 0x06
#define RF_BEHAVIOR "m2r_rf" /* 2.4GHz 対応の構成 (m2r-rf) だけにある */

__weak bool m2r_rf_active(void) { return false; }

extern uint8_t m2r_mode(void);
static uint8_t current_layer = 0;
static bool layer_notify_enabled = false;
static bool status_notify_enabled = false;
static bool host_os_notify_enabled = false;

static struct k_mutex cmd_mutex;
static uint8_t pending_opcode = 0;
static uint8_t pending_arg = 0;

static uint8_t profile_count_clamped(void) {
    return (uint8_t)MIN((int)ZMK_BLE_PROFILE_COUNT, M2R_MAX_PROFILES);
}

static uint8_t encode_profile_flags(uint8_t idx, int active_idx) {
    uint8_t flags = 0;
    if (!zmk_ble_profile_is_open(idx)) {
        flags |= 0x01;
    }
    if (zmk_ble_profile_is_connected(idx)) {
        flags |= 0x02;
    }
    if ((int)idx == active_idx) {
        flags |= 0x04;
    }
    return flags;
}

static size_t build_status_full(uint8_t *buf) {
    uint8_t count = profile_count_clamped();
    int active_idx = zmk_ble_active_profile_index();

    buf[0] = M2R_STATUS_VERSION;
    buf[1] = (uint8_t)zmk_endpoint_get_selected().transport;
    buf[2] = (uint8_t)zmk_endpoint_get_preferred_transport();
    buf[3] = (uint8_t)(active_idx >= 0 ? active_idx : 0);
    buf[4] = count;

    for (uint8_t i = 0; i < count; i++) {
        uint8_t *slot = &buf[5 + i * 8];
        slot[0] = encode_profile_flags(i, active_idx);
        bt_addr_le_t *addr = zmk_ble_profile_address(i);
        if (addr && (slot[0] & 0x01)) {
            slot[1] = addr->type;
            memcpy(&slot[2], addr->a.val, 6);
        } else {
            slot[1] = 0;
            memset(&slot[2], 0, 6);
        }
    }

    return 5 + (size_t)count * 8;
}

static size_t build_status_notify(uint8_t *buf) {
    uint8_t count = profile_count_clamped();
    int active_idx = zmk_ble_active_profile_index();

    buf[0] = M2R_STATUS_VERSION;
    buf[1] = (uint8_t)zmk_endpoint_get_selected().transport;
    buf[2] = (uint8_t)zmk_endpoint_get_preferred_transport();
    buf[3] = (uint8_t)(active_idx >= 0 ? active_idx : 0);
    buf[4] = count;

    for (uint8_t i = 0; i < count; i++) {
        buf[5 + i] = encode_profile_flags(i, active_idx);
    }

    return 5 + (size_t)count;
}

static void layer_ccc_cfg_changed(const struct bt_gatt_attr *attr, uint16_t value) {
    ARG_UNUSED(attr);
    layer_notify_enabled = (value == BT_GATT_CCC_NOTIFY);
}

static void status_ccc_cfg_changed(const struct bt_gatt_attr *attr, uint16_t value) {
    ARG_UNUSED(attr);
    status_notify_enabled = (value == BT_GATT_CCC_NOTIFY);
}

static void host_os_ccc_cfg_changed(const struct bt_gatt_attr *attr, uint16_t value) {
    ARG_UNUSED(attr);
    host_os_notify_enabled = (value == BT_GATT_CCC_NOTIFY);
}

static ssize_t read_active_layer(struct bt_conn *conn, const struct bt_gatt_attr *attr, void *buf,
                                 uint16_t len, uint16_t offset) {
    current_layer = (uint8_t)zmk_keymap_highest_layer_active();
    uint8_t value[] = {current_layer, m2r_mode()};
    return bt_gatt_attr_read(conn, attr, buf, len, offset, value, sizeof(value));
}

static ssize_t read_status(struct bt_conn *conn, const struct bt_gatt_attr *attr, void *buf,
                           uint16_t len, uint16_t offset) {
    uint8_t payload[M2R_STATUS_FULL_BUF_SIZE];
    size_t payload_len = build_status_full(payload);
    return bt_gatt_attr_read(conn, attr, buf, len, offset, payload, payload_len);
}

static struct k_work_delayable control_work;

static ssize_t write_control(struct bt_conn *conn, const struct bt_gatt_attr *attr, const void *buf,
                             uint16_t len, uint16_t offset, uint8_t flags) {
    ARG_UNUSED(conn);
    ARG_UNUSED(attr);
    ARG_UNUSED(flags);

    if (offset != 0 || len < 2) {
        return BT_GATT_ERR(BT_ATT_ERR_INVALID_ATTRIBUTE_LEN);
    }

    const uint8_t *data = (const uint8_t *)buf;
    uint8_t opcode = data[0];
    uint8_t arg = data[1];

    switch (opcode) {
    case M2R_CMD_SET_OUTPUT:
        if (arg > 2) {
            return BT_GATT_ERR(BT_ATT_ERR_VALUE_NOT_ALLOWED);
        }
        break;
    case M2R_CMD_SELECT_PROFILE:
    case M2R_CMD_CLEAR_PROFILE:
        if (arg >= ZMK_BLE_PROFILE_COUNT) {
            return BT_GATT_ERR(BT_ATT_ERR_VALUE_NOT_ALLOWED);
        }
        break;
    case M2R_CMD_CLEAR_ALL:
        break;
    case M2R_CMD_OTA:
        if (len != 6 || arg > 1 || sys_get_le32(data + 2) != M2R_OTA_CONFIRM) {
            return BT_GATT_ERR(BT_ATT_ERR_VALUE_NOT_ALLOWED);
        }
        if (arg == 1) {
            return m2r_ota_restart_left() ? BT_GATT_ERR(BT_ATT_ERR_UNLIKELY) : len;
        }
        m2r_ota_restart();
        return len;
    case M2R_CMD_USE_DONGLE:
        /* 1 は切り替え。2 以上は m2r_rf の引数と同じ(選ぶ 2〜6、登録 10〜14、解除 20〜24) */
        if (arg < 1 || arg > 24 || (arg >= 10 ? arg % 10 > 4 : arg > 6)) {
            return BT_GATT_ERR(BT_ATT_ERR_VALUE_NOT_ALLOWED);
        }
        if (!zmk_behavior_get_binding(RF_BEHAVIOR)) {
            return BT_GATT_ERR(BT_ATT_ERR_NOT_SUPPORTED);
        }
        break;
    default:
        return BT_GATT_ERR(BT_ATT_ERR_NOT_SUPPORTED);
    }

    k_mutex_lock(&cmd_mutex, K_FOREVER);
    pending_opcode = opcode;
    pending_arg = arg;
    k_mutex_unlock(&cmd_mutex);

    // GATT Write Response がホストへ返ってから切断・切替を実行する
    k_work_reschedule(&control_work, K_MSEC(50));
    return len;
}

static ssize_t read_encoder_cfg(struct bt_conn *conn, const struct bt_gatt_attr *attr, void *buf,
                                uint16_t len, uint16_t offset) {
    uint8_t payload[M2R_ENC_READ_BUF_MAX];
    size_t payload_len = m2r_encoder_serialize_state(payload, sizeof(payload));
    return bt_gatt_attr_read(conn, attr, buf, len, offset, payload, payload_len);
}

static ssize_t write_encoder_cfg(struct bt_conn *conn, const struct bt_gatt_attr *attr,
                                 const void *buf, uint16_t len, uint16_t offset, uint8_t flags) {
    ARG_UNUSED(conn);
    ARG_UNUSED(attr);
    ARG_UNUSED(flags);

    if (offset != 0 || len < 1) {
        return BT_GATT_ERR(BT_ATT_ERR_INVALID_ATTRIBUTE_LEN);
    }

    int rc = m2r_encoder_handle_write((const uint8_t *)buf, len);
    if (rc == -EINVAL) {
        return BT_GATT_ERR(BT_ATT_ERR_INVALID_ATTRIBUTE_LEN);
    }
    if (rc == -EDOM) {
        return BT_GATT_ERR(BT_ATT_ERR_VALUE_NOT_ALLOWED);
    }
    if (rc < 0) {
        return BT_GATT_ERR(BT_ATT_ERR_NOT_SUPPORTED);
    }
    return len;
}

static void notify_host_os_work_cb(struct k_work *work);
static K_WORK_DEFINE(notify_host_os_work, notify_host_os_work_cb);

static ssize_t read_host_os_cfg(struct bt_conn *conn, const struct bt_gatt_attr *attr, void *buf,
                                uint16_t len, uint16_t offset) {
    uint8_t payload[M2R_HOST_OS_READ_BUF_MAX];
    size_t payload_len = m2r_host_os_serialize_state(payload, sizeof(payload));
    return bt_gatt_attr_read(conn, attr, buf, len, offset, payload, payload_len);
}

static ssize_t write_host_os_cfg(struct bt_conn *conn, const struct bt_gatt_attr *attr,
                                 const void *buf, uint16_t len, uint16_t offset, uint8_t flags) {
    ARG_UNUSED(conn);
    ARG_UNUSED(attr);
    ARG_UNUSED(flags);

    if (offset != 0 || len < 2) {
        return BT_GATT_ERR(BT_ATT_ERR_INVALID_ATTRIBUTE_LEN);
    }

    int rc = m2r_host_os_handle_write((const uint8_t *)buf, len);
    if (rc == -EINVAL) {
        return BT_GATT_ERR(BT_ATT_ERR_INVALID_ATTRIBUTE_LEN);
    }
    if (rc == -EDOM) {
        return BT_GATT_ERR(BT_ATT_ERR_VALUE_NOT_ALLOWED);
    }
    if (rc < 0) {
        return BT_GATT_ERR(BT_ATT_ERR_NOT_SUPPORTED);
    }
    if (host_os_notify_enabled) {
        k_work_submit(&notify_host_os_work);
    }
    return len;
}

/*
 * attrs インデックス構成:
 *   [0] Primary Service (7d2e0000)
 *   [1] Layer Char Decl (7d2e0001)   / [2] Value / [3] CCC
 *   [4] Status Char Decl (7d2e0002)  / [5] Value / [6] CCC
 *   [7] Control Char Decl (7d2e0003) / [8] Value
 *   [9] Encoder Char Decl (7d2e0004) / [10] Value
 *   [11] Host OS Char Decl (7d2e0005)/ [12] Value / [13] CCC
 */
BT_GATT_SERVICE_DEFINE(
    m2r_layer_svc, BT_GATT_PRIMARY_SERVICE(BT_UUID_DECLARE_128(M2R_LAYER_SVC_UUID)),
    BT_GATT_CHARACTERISTIC(BT_UUID_DECLARE_128(M2R_LAYER_CHRC_UUID),
                           BT_GATT_CHRC_READ | BT_GATT_CHRC_NOTIFY, BT_GATT_PERM_READ_ENCRYPT,
                           read_active_layer, NULL, &current_layer),
    BT_GATT_CCC(layer_ccc_cfg_changed, BT_GATT_PERM_READ_ENCRYPT | BT_GATT_PERM_WRITE_ENCRYPT),
    BT_GATT_CHARACTERISTIC(BT_UUID_DECLARE_128(M2R_STATUS_CHRC_UUID),
                           BT_GATT_CHRC_READ | BT_GATT_CHRC_NOTIFY, BT_GATT_PERM_READ_ENCRYPT,
                           read_status, NULL, NULL),
    BT_GATT_CCC(status_ccc_cfg_changed, BT_GATT_PERM_READ_ENCRYPT | BT_GATT_PERM_WRITE_ENCRYPT),
    BT_GATT_CHARACTERISTIC(BT_UUID_DECLARE_128(M2R_CONTROL_CHRC_UUID), BT_GATT_CHRC_WRITE,
                           BT_GATT_PERM_WRITE_ENCRYPT, NULL, write_control, NULL),
    BT_GATT_CHARACTERISTIC(BT_UUID_DECLARE_128(M2R_ENCODER_CHRC_UUID),
                           BT_GATT_CHRC_READ | BT_GATT_CHRC_WRITE,
                           BT_GATT_PERM_READ_ENCRYPT | BT_GATT_PERM_WRITE_ENCRYPT,
                           read_encoder_cfg, write_encoder_cfg, NULL),
    BT_GATT_CHARACTERISTIC(BT_UUID_DECLARE_128(M2R_HOST_OS_CHRC_UUID),
                           BT_GATT_CHRC_READ | BT_GATT_CHRC_WRITE | BT_GATT_CHRC_NOTIFY,
                           BT_GATT_PERM_READ_ENCRYPT | BT_GATT_PERM_WRITE_ENCRYPT,
                           read_host_os_cfg, write_host_os_cfg, NULL),
    BT_GATT_CCC(host_os_ccc_cfg_changed, BT_GATT_PERM_READ_ENCRYPT | BT_GATT_PERM_WRITE_ENCRYPT),
    BT_GATT_CHARACTERISTIC(BT_UUID_DECLARE_128(M2R_LIBRARY_UUID),
                           BT_GATT_CHRC_READ | BT_GATT_CHRC_WRITE,
                           BT_GATT_PERM_READ_ENCRYPT | BT_GATT_PERM_WRITE_ENCRYPT,
                           library_read, library_write, NULL));

static void notify_layer_work_cb(struct k_work *work) {
    ARG_UNUSED(work);
    if (!layer_notify_enabled) {
        return;
    }
    uint8_t val[] = {current_layer, m2r_mode()};
    (void)bt_gatt_notify(NULL, &m2r_layer_svc.attrs[1], val, sizeof(val));
}

static K_WORK_DEFINE(notify_layer_work, notify_layer_work_cb);

void m2r_game_changed(void) {
    if (layer_notify_enabled) k_work_submit(&notify_layer_work);
}

static void notify_status_work_cb(struct k_work *work) {
    ARG_UNUSED(work);
    if (!status_notify_enabled) {
        return;
    }
    uint8_t payload[M2R_STATUS_NOTIFY_BUF_SIZE];
    size_t len = build_status_notify(payload);
    (void)bt_gatt_notify(NULL, &m2r_layer_svc.attrs[4], payload, len);
}

static K_WORK_DEFINE(notify_status_work, notify_status_work_cb);

/* Direction: 1 = dongle, 2 = Bluetooth. Separate from the actual endpoint.
 * The USB poll and ESB layer report keep the intent until reboot or failure. */
static atomic_t switch_target;
uint8_t m2r_switch_target(void) { return atomic_get(&switch_target); }
void m2r_switch_start(uint8_t target) {
    atomic_set(&switch_target, target);
    if (target != 2 && status_notify_enabled) {
        uint8_t event[] = {0xf1, target};
        (void)bt_gatt_notify(NULL, &m2r_layer_svc.attrs[4], event, sizeof(event));
    }
}

static void notify_host_os_work_cb(struct k_work *work) {
    ARG_UNUSED(work);
    if (!host_os_notify_enabled) {
        return;
    }
    uint8_t payload[M2R_HOST_OS_READ_BUF_MAX];
    size_t len = m2r_host_os_serialize_state(payload, sizeof(payload));
    if (len > 0) {
        (void)bt_gatt_notify(NULL, &m2r_layer_svc.attrs[11], payload, len);
    }
}

static void control_work_cb(struct k_work *work) {
    ARG_UNUSED(work);

    k_mutex_lock(&cmd_mutex, K_FOREVER);
    uint8_t opcode = pending_opcode;
    uint8_t arg = pending_arg;
    pending_opcode = 0;
    k_mutex_unlock(&cmd_mutex);

    switch (opcode) {
    case M2R_CMD_SET_OUTPUT:
        if (arg == 0) {
            (void)zmk_endpoint_set_preferred_transport(ZMK_TRANSPORT_USB);
        } else if (arg == 1) {
            (void)zmk_endpoint_set_preferred_transport(ZMK_TRANSPORT_BLE);
        } else {
            (void)zmk_endpoint_toggle_preferred_transport();
        }
        break;
    case M2R_CMD_SELECT_PROFILE:
        (void)zmk_ble_prof_select(arg);
        break;
    case M2R_CMD_CLEAR_PROFILE: {
        // ZMK の公開 API はアクティブプロファイル削除のみのため、別スロットは一時切替して戻す
        int prev = zmk_ble_active_profile_index();
        if (prev >= 0 && (uint8_t)prev != arg) {
            (void)zmk_ble_prof_select(arg);
            zmk_ble_clear_bonds();
            (void)zmk_ble_prof_select((uint8_t)prev);
        } else {
            zmk_ble_clear_bonds();
        }
        m2r_host_os_reset_bt_slot(arg);
        break;
    }
    case M2R_CMD_CLEAR_ALL:
        zmk_ble_clear_all_bonds();
        m2r_host_os_reset_all_bt_slots();
        break;
    case M2R_CMD_USE_DONGLE:
        if (arg > 1 || !m2r_rf_active()) { /* キーを押したときと同じ処理 */
            struct zmk_behavior_binding b = {.behavior_dev = RF_BEHAVIOR,
                                             .param1 = arg == 1 ? 0 : arg};
            struct zmk_behavior_binding_event ev = {.timestamp = k_uptime_get()};
            (void)behavior_keymap_binding_pressed(&b, ev);
        }
        return;
    default:
        return;
    }

    if (status_notify_enabled) {
        k_work_submit(&notify_status_work);
    }
    if (host_os_notify_enabled) {
        k_work_submit(&notify_host_os_work);
    }
}

static int m2r_gatt_init(void) {
    k_mutex_init(&cmd_mutex);
    k_work_init_delayable(&control_work, control_work_cb);
    return 0;
}

SYS_INIT(m2r_gatt_init, APPLICATION, CONFIG_APPLICATION_INIT_PRIORITY);

static int m2r_event_cb(const zmk_event_t *eh) {
    if (as_zmk_layer_state_changed(eh)) {
        uint8_t next = (uint8_t)zmk_keymap_highest_layer_active();
        if (next != current_layer) {
            current_layer = next;
            if (layer_notify_enabled) {
                k_work_submit(&notify_layer_work);
            }
        }
        return 0;
    }

    if (as_zmk_endpoint_changed(eh) || as_zmk_ble_active_profile_changed(eh)) {
        if (status_notify_enabled) {
            k_work_submit(&notify_status_work);
        }
        if (host_os_notify_enabled) {
            k_work_submit(&notify_host_os_work);
        }
        return 0;
    }

    return 0;
}

ZMK_LISTENER(m2r_layer_gatt, m2r_event_cb);
ZMK_SUBSCRIPTION(m2r_layer_gatt, zmk_layer_state_changed);
ZMK_SUBSCRIPTION(m2r_layer_gatt, zmk_endpoint_changed);
ZMK_SUBSCRIPTION(m2r_layer_gatt, zmk_ble_active_profile_changed);

/* One outstanding request. The second CDC interface belongs to ZMK Studio. */
#include <zephyr/drivers/uart.h>
static const struct device *const control = DEVICE_DT_GET(DT_NODELABEL(board_cdc_acm_uart));
K_MSGQ_DEFINE(usb_bytes, 1, 128, 1);

static void receive_usb(const struct device *dev, void *user) {
    uint8_t b;
    if (uart_irq_update(dev) && uart_irq_rx_ready(dev)) {
        while (uart_fifo_read(dev, &b, 1) == 1) {
            k_msgq_put(&usb_bytes, &b, K_NO_WAIT);
        }
    }
}

#include <zmk/battery.h>
#include <zmk/split/central.h>

extern uint8_t m2r_output_flags(void);

int m2r_live_request(uint8_t op, uint8_t *data, uint8_t len, uint8_t *out) {
    if (len) {
        switch (op) {
        case 1: return write_control(NULL, NULL, data, len, 0, 0);
        case 2: return write_encoder_cfg(NULL, NULL, data, len, 0, 0);
        case 3: return write_host_os_cfg(NULL, NULL, data, len, 0, 0);
        case 4: return library_write(NULL, NULL, data, len, 0, 0);
        default: return -EINVAL;
        }
    }
    switch (op) {
    case 0: out[0] = IS_ENABLED(CONFIG_ZMK_STUDIO_RPC); return 1;
    case 1: return build_status_full(out);
    case 2: return m2r_encoder_serialize_state(out, M2R_ENC_READ_BUF_MAX);
    case 3: return m2r_host_os_serialize_state(out, M2R_HOST_OS_READ_BUF_MAX);
    case 4: return library_read(NULL, &m2r_layer_svc.attrs[15], out, 512, 0);
    case 5: {
        uint8_t mode = m2r_mode();
        out[0] = zmk_keymap_highest_layer_active();
        out[1] = zmk_battery_state_of_charge();
        out[2] = 255;
        if (zmk_split_central_get_peripheral_battery_level(0, &out[2]) || !out[2]) out[2] = 255;
        out[3] = (mode == 2 ? BIT(4) : mode) | m2r_output_flags() | (m2r_switch_target() << 6);
        return 4;
    }
    default: return -EINVAL;
    }
}

static void usb_main(void) {
    if (!device_is_ready(control) || uart_irq_callback_user_data_set(control, receive_usb, NULL)) {
        return;
    }
    uart_irq_rx_enable(control);
    for (;;) {
        uint8_t header[5], data[64], out[512];
        k_msgq_get(&usb_bytes, header, K_FOREVER);
        if (header[0] != 'M') continue;
        int i = 1;
        while (i < 5 && !k_msgq_get(&usb_bytes, header+i, K_MSEC(200))) i++;
        if (i != 5 || memcmp(header, "M2R", 3) || header[4] > sizeof(data)) continue;
        int len = header[4];
        for (i = 0; i < len; i++) {
            if (k_msgq_get(&usb_bytes, data+i, K_MSEC(200))) break;
        }
        if (i != len) continue;
        int n = m2r_live_request(header[3], data, len, out);
        if (len && n >= 0) n = 0;
        for (i = 0; i < 4; i++) uart_poll_out(control, header[i]);
        uart_poll_out(control, n & 255);
        uart_poll_out(control, (n >> 8) & 255);
        for (i = 0; i < n; i++) uart_poll_out(control, out[i]);
    }
}
K_THREAD_DEFINE(m2r_usb, 4096, usb_main, NULL, NULL, NULL, 9, 0, 0);
