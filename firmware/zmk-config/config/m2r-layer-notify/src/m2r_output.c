/*
 * 優先する出力先の初期値を、USB ではなく無線にする。
 *
 * ZMK の初期値は USB なので、充電などで PC に USB をつなぐと、切り替えていなくても USB が選ばれる。
 * 一度でも切り替えて保存した値は、USB でも無線でも ZMK がそのまま復元するので、ここでは触らない。
 * 無線がつながっていない間に ZMK が USB へ自動で切り替える動作も、保存値も変えない。
 */

#include <errno.h>

#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/settings/settings.h>

#include <zmk/endpoints.h>

LOG_MODULE_DECLARE(zmk, CONFIG_ZMK_LOG_LEVEL);

/* Console が切り替えを表示するための状態。bit1 = 対応、bit2 = USB へ出力中、bit3 = USB を優先 */
uint8_t m2r_output_flags(void) {
    return BIT(1) | (zmk_endpoint_get_selected().transport == ZMK_TRANSPORT_USB ? BIT(2) : 0) |
           (zmk_endpoint_get_preferred_transport() == ZMK_TRANSPORT_USB ? BIT(3) : 0);
}

#if IS_ENABLED(CONFIG_SETTINGS) && IS_ENABLED(CONFIG_ZMK_USB) && IS_ENABLED(CONFIG_ZMK_BLE)

/* ZMK の app/src/endpoints.c が使う名前。"preferred" は旧形式で、読み込み時に "preferred2" へ移される */
static int find_saved(const char *name, size_t len, settings_read_cb read_cb, void *cb_arg,
                      void *param) {
    ARG_UNUSED(len);
    ARG_UNUSED(read_cb);
    ARG_UNUSED(cb_arg);

    if (name && (settings_name_steq(name, "preferred2", NULL) ||
                 settings_name_steq(name, "preferred", NULL))) {
        *(bool *)param = true;
    }
    return 0;
}

static int output_set(const char *name, size_t len, settings_read_cb read_cb, void *cb_arg) {
    ARG_UNUSED(name);
    ARG_UNUSED(len);
    ARG_UNUSED(read_cb);
    ARG_UNUSED(cb_arg);
    return -ENOENT;
}

/* すべての設定を読み終えた後に呼ばれる */
static int output_commit(void) {
    static bool done;
    bool saved = false;

    if (done) {
        return 0;
    }
    done = true;

    int err = settings_load_subtree_direct("endpoints", find_saved, &saved);
    if (err || saved) {
        return err;
    }
    LOG_INF("優先する出力先が未保存のため、無線にします");
    /* ZMK が保存するので、次の起動からは何もしない */
    return zmk_endpoint_set_preferred_transport(ZMK_TRANSPORT_BLE);
}

SETTINGS_STATIC_HANDLER_DEFINE(m2r_output, "m2r/output", NULL, output_set, output_commit, NULL);

#endif
