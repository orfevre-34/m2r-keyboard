# M2R の USB ドングル(nRF52840)。ZMK は使わず、左右と同じ core/ と無線ドライバーを使う。
cmake_minimum_required(VERSION 3.20.0)
find_package(Zephyr REQUIRED HINTS $ENV{ZEPHYR_BASE})
project(m2r_dongle)

target_include_directories(app PRIVATE ../core ../src)
target_sources(app PRIVATE
  src/main.c
  ../core/rf_crypto.c ../core/rf_queue.c ../core/rf_proto.c ../core/rf_prx.c
  ../core/rf_host.c
  ../src/rf_radio.c ../src/rf_crypto_port.c ../src/rf_pair.c)

# 標準要求のたびに呼ばれる関数を差し替えて、文字列記述子の要求を記録する(PC の OS の推定に使う)
zephyr_ld_options(-Wl,--wrap=usb_handle_os_desc)
