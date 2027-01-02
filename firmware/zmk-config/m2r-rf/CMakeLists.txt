if(CONFIG_M2R_RF)
  zephyr_include_directories(core src)
  target_sources(app PRIVATE
    core/rf_crypto.c core/rf_queue.c core/rf_proto.c core/rf_ptx.c
    core/rf_boot.c core/rf_ota.c
    src/rf_radio.c src/rf_crypto_port.c src/m2r_rf.c src/m2r_rf_link.c
    src/m2r_rf_ota.c src/m2r_rf_swap.c)
  # RAM で実行する関数。フラッシュ上の関数や表を使うコードを、コンパイラーに作らせない
  set_property(SOURCE src/m2r_rf_swap.c TARGET_DIRECTORY app APPEND PROPERTY COMPILE_OPTIONS
    -fno-builtin -fno-tree-loop-distribute-patterns -fno-jump-tables -fno-stack-protector)

  # BLE のスタックを起動する箇所だけを差し替える。BLE モードでは元の関数をそのまま呼ぶ
  set(wraps bt_enable)
  if(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
    target_sources(app PRIVATE
      src/m2r_rf_right.c src/rf_pair.c src/m2r_rf_live.c core/rf_host.c)
    # 右の物理キーだけを対象にします。ZMK が再処理するイベントには適用しません。
    set_property(SOURCE "${APPLICATION_SOURCE_DIR}/src/physical_layouts.c" TARGET_DIRECTORY app
                 APPEND PROPERTY COMPILE_DEFINITIONS raise_zmk_position_state_changed=m2r_rf_local_key)
    # Select our Studio transport only for RPC, never for keyboard HID.
    set_property(SOURCE "${APPLICATION_SOURCE_DIR}/src/studio/rpc.c" TARGET_DIRECTORY app
                 APPEND PROPERTY COMPILE_DEFINITIONS zmk_endpoint_get_selected=m2r_rpc_endpoint)
    # 2.4GHz の間の BT_SEL は、BLE への切り替えを兼ねる。Console からの BT プロファイルの操作は変えないので、
    # 関数全体ではなくビヘイビアからの呼び出しだけを差し替える
    set_property(SOURCE "${APPLICATION_SOURCE_DIR}/src/behaviors/behavior_bt.c" TARGET_DIRECTORY app
                 APPEND PROPERTY COMPILE_DEFINITIONS zmk_ble_prof_select=m2r_bt_select)
    list(APPEND wraps
      zmk_hog_send_keyboard_report zmk_hog_send_consumer_report zmk_hog_send_mouse_report
      zmk_ble_active_profile_is_connected zmk_ble_clear_bonds zmk_ble_clear_all_bonds
      zmk_ble_prof_disconnect
      zmk_endpoint_set_preferred_transport zmk_endpoint_toggle_preferred_transport)
  else()
    target_sources(app PRIVATE src/m2r_rf_left.c)
    list(APPEND wraps zmk_split_bt_peripheral_is_connected)
  endif()
  foreach(f ${wraps})
    zephyr_ld_options(-Wl,--wrap=${f})
  endforeach()

  if(CONFIG_RGBLED_WIDGET)
    # モジュールを読み込む順序に左右されないよう、LED のソースは絶対パスで指定する
    set(led_src ${ZEPHYR_ZMK_RGBLED_WIDGET_MODULE_DIR}/src/widget.c)
    if(NOT EXISTS ${led_src})
      message(FATAL_ERROR "zmk-rgbled-widget の widget.c が見つかりません: ${led_src}")
    endif()
    set_property(SOURCE ${led_src} TARGET_DIRECTORY app APPEND PROPERTY
      COMPILE_OPTIONS -include ${CMAKE_CURRENT_LIST_DIR}/src/rf_led_color.h)
  endif()
endif()
