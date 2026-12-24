target_sources(app PRIVATE src/m2r_dfu.c)
if(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
  target_sources(app PRIVATE src/m2r_host_os.c src/m2r_encoder.c src/m2r_trackball.c src/m2r_game.c)
  # Intercept only top-level dispatch. A global --wrap would also see macro and
  # hold-tap children, which can reuse the physical encoder switch position.
  set_property(SOURCE "${APPLICATION_SOURCE_DIR}/src/keymap.c" "${APPLICATION_SOURCE_DIR}/src/combo.c"
               TARGET_DIRECTORY app APPEND PROPERTY COMPILE_DEFINITIONS
               zmk_behavior_invoke_binding=m2r_game_invoke_binding)
  if(CONFIG_ZMK_BLE)
    target_sources(app PRIVATE src/layer_gatt.c src/m2r_library.c)
  endif()
endif()
