use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use tauri::AppHandle;

static APP: OnceLock<AppHandle> = OnceLock::new();
static PRESSED: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

extern "C" {
    fn m2r_start_hud(callback: extern "C" fn(usize, bool)) -> bool;
}

fn should_toggle(pressed: &mut HashSet<usize>, device: usize, down: bool) -> bool {
    if down {
        pressed.insert(device)
    } else {
        pressed.remove(&device);
        false
    }
}

extern "C" fn change(device: usize, down: bool) {
    let pressed = PRESSED.get_or_init(Default::default);
    let toggle = pressed
        .lock()
        .is_ok_and(|mut keys| should_toggle(&mut keys, device, down));
    if toggle {
        if let Some(app) = APP.get() {
            super::toggle_hud_window(app);
        }
    }
}

pub fn start(app: &AppHandle) {
    // コールバックとアプリの参照はプロセス終了まで有効です。
    if APP.set(app.clone()).is_ok() && !unsafe { m2r_start_hud(change) } {
        eprintln!("F24 の監視を開始できません。入力監視を許可して再起動してください。");
    }
}

#[test]
fn toggle_once_per_press_and_reset_on_release_or_disconnect() {
    let mut keys = HashSet::new();
    assert!(!should_toggle(&mut keys, 1, false));
    assert!(should_toggle(&mut keys, 1, true));
    assert!(!should_toggle(&mut keys, 1, true));
    assert!(should_toggle(&mut keys, 2, true));
    assert!(!should_toggle(&mut keys, 1, false));
    assert!(!should_toggle(&mut keys, 2, true));
    assert!(should_toggle(&mut keys, 1, true));
}
