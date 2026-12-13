// リリースビルド時に余計なコンソールウィンドウを出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    m2r_console_lib::run()
}
