if(CONFIG_ZMK_SPLIT_ROLE_CENTRAL AND CONFIG_ZMK_BLE)
  target_sources(app PRIVATE src/layer_gatt.c)
endif()
