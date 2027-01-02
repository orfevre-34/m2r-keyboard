use crate::{ota, settings, update_over_rf};
use std::ffi::OsString;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

const USAGE: &str = "m2r-console ota status [秒数]\nm2r-console ota [--check] left|right <UF2>\nm2r-console ota [--check] both <UF2のフォルダ>\n--check はファイルだけを検査します。指定しなければドングル経由で更新します。";

/// GUI と CLI が同時に同じドングルを使って更新するのを防ぎます。
pub fn lock() -> Result<File, String> {
    let root = settings::app_data_dir();
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("ota.lock"))
        .map_err(|e| e.to_string())?;
    file.try_lock().map_err(|e| match e {
        std::fs::TryLockError::WouldBlock => "ほかの更新が実行中です。".to_owned(),
        std::fs::TryLockError::Error(e) => e.to_string(),
    })?;
    Ok(file)
}

fn targets(args: &[OsString]) -> Result<Vec<(&'static str, PathBuf)>, String> {
    let [side, path] = args else {
        return Err(USAGE.into());
    };
    let path = PathBuf::from(path);
    match side.to_str() {
        Some("left") => Ok(vec![("left", path)]),
        Some("right") => Ok(vec![("right", path)]),
        Some("both") if !path.as_os_str().is_empty() => Ok(vec![
            ("left", path.join("m2r_left.uf2")),
            ("right", path.join("m2r_right.uf2")),
        ]),
        _ => Err(USAGE.into()),
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn status(args: &[OsString]) -> Result<(), String> {
    use std::time::{Duration, Instant};
    let seconds = match args {
        [] => 0,
        [value] => value
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or(USAGE)?,
        _ => return Err(USAGE.into()),
    };
    let device = crate::dongle::open_device().ok_or("ドングルを開けません。")?;
    let start = Instant::now();
    let mut last = None;
    loop {
        let sample = crate::dongle::read_state(&device);
        let links = sample.map(|s| (s.left, s.right));
        let end = start.elapsed().as_secs() >= u64::from(seconds);
        if last != Some(links) || end {
            let event = serde_json::json!({
                "phase": "status", "elapsedMs": start.elapsed().as_millis(),
                "readable": sample.is_some(), "left": sample.map(|s| s.left),
                "right": sample.map(|s| s.right),
                "leftBattery": sample.and_then(|s| s.left_battery),
                "rightBattery": sample.and_then(|s| s.right_battery)
            });
            writeln!(std::io::stdout(), "{event}").map_err(|e| e.to_string())?;
            last = Some(links);
        }
        if end {
            return sample
                .map(|_| ())
                .ok_or_else(|| "状態を取得できません。".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn run(args: Vec<OsString>) -> Result<(), String> {
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    #[cfg(any(windows, target_os = "macos"))]
    if args.first().is_some_and(|a| a == "status") {
        return status(&args[1..]);
    }
    let check = args.first().is_some_and(|a| a == "--check");
    let mut images = Vec::new();
    // 両方を検査してから、最初の書き込みを開始します。
    for (side, path) in targets(&args[usize::from(check)..])? {
        let id = ota::side_id(side)?;
        let raw = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let image = ota::parse_uf2(&raw)?;
        ota::check(&image, id, true)?;
        eprintln!("{}用を確認しました {}", ota::side_name(id), path.display());
        images.push((side, id, image));
    }
    if check {
        return Ok(());
    }
    let _lock = lock()?;
    for (side, id, image) in images {
        let mut progress = ota::Tracker::new("rf", side, |p| {
            // 出力先が閉じられても書き込みは続けます。
            let _ = writeln!(std::io::stdout(), "{}", serde_json::json!(p));
        });
        let result = update_over_rf(&image, id, &AtomicBool::new(false), &mut progress);
        progress.finish(&result, false);
        result?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_explicit_target_and_path() {
        assert!(targets(&[]).is_err());
        assert!(targets(&["right".into()]).is_err());
        assert!(targets(&["unknown".into(), "file".into()]).is_err());
        assert!(targets(&["both".into(), "".into()]).is_err());
        let files = targets(&["both".into(), "out".into()]).unwrap();
        assert_eq!(
            files,
            vec![
                ("left", PathBuf::from("out/m2r_left.uf2")),
                ("right", PathBuf::from("out/m2r_right.uf2"))
            ]
        );
    }

    #[test]
    fn update_lock_excludes_concurrent_writers() {
        let guard = lock().unwrap();
        assert!(lock().is_err());
        drop(guard);
        assert!(lock().is_ok());
    }
}
