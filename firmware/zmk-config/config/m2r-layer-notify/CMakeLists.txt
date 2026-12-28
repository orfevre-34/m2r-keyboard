target_sources(app PRIVATE src/m2r_dfu.c)
if(CONFIG_ZMK_SPLIT_ROLE_CENTRAL)
  target_sources(app PRIVATE src/m2r_host_os.c src/m2r_encoder.c src/m2r_trackball.c src/m2r_game.c
    src/m2r_output.c)
  if(CONFIG_PMW3610_ALT)
    # m2r_trackball.c restarts the driver's one-shot init, so it needs pixart_data.
    set_property(SOURCE src/m2r_trackball.c TARGET_DIRECTORY app APPEND PROPERTY
                 INCLUDE_DIRECTORIES "${ZEPHYR_ZMK_PMW3610_DRIVER_MODULE_DIR}/src")
  endif()
  # Intercept only top-level dispatch. A global --wrap would also see macro and
  # hold-tap children, which can reuse the physical encoder switch position.
  set_property(SOURCE "${APPLICATION_SOURCE_DIR}/src/keymap.c" "${APPLICATION_SOURCE_DIR}/src/combo.c"
               TARGET_DIRECTORY app APPEND PROPERTY COMPILE_DEFINITIONS
               zmk_behavior_invoke_binding=m2r_game_invoke_binding)
  # ZMK keeps hold-tap settings in const device data. Add a per-press snapshot
  # to a build-local copy; keep the original decision logic and Studio IDs.
  set(ht_src "${APPLICATION_SOURCE_DIR}/src/behaviors/behavior_hold_tap.c")
  set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${ht_src}")
  file(READ "${ht_src}" ht)
  set(anchor "undecided_hold_tap = hold_tap;")
  string(FIND "${ht}" "${anchor}" anchor_idx)
  if(anchor_idx EQUAL -1)
    message(FATAL_ERROR "ZMK hold-tap implementation changed; review M2R timing hook")
  endif()
  string(REPLACE "${anchor}" [=[
    extern void m2r_hold_adjust(const char *, int *, bool *);
    static struct behavior_hold_tap_config snapshots[ZMK_BHV_HOLD_TAP_MAX_HELD];
    /* Never truncate the flexible array of positional triggers on custom nodes. */
    if (!cfg->hold_trigger_key_positions_len) {
        struct behavior_hold_tap_config *copy = &snapshots[hold_tap - active_hold_taps];
        *copy = *cfg;
        bool prefer = false;
        m2r_hold_adjust(binding->behavior_dev, &copy->tapping_term_ms, &prefer);
        if (prefer) {
            copy->flavor = FLAVOR_HOLD_PREFERRED;
            copy->require_prior_idle_ms = 0;
            copy->quick_tap_ms = 0;
        }
        cfg = hold_tap->config = copy;
    }
    undecided_hold_tap = hold_tap;
  ]=] ht "${ht}")
  set_property(SOURCE "${ht_src}" TARGET_DIRECTORY app PROPERTY HEADER_FILE_ONLY TRUE)
  file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/m2r_hold_tap.c" "${ht}")
  target_sources(app PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/m2r_hold_tap.c")
  if(CONFIG_ZMK_BLE)
    target_sources(app PRIVATE src/layer_gatt.c src/m2r_library.c)
  endif()
endif()
