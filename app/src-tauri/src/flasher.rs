//! Docker 経由の ZMK ビルド (build.ps1) と UF2 ブートローダードライブ検出・書き込み。

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Uf2DriveInfo {
    pub drive_root: String,
    pub model: String,
    pub board_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Uf2Artifact {
    pub name: String,
    pub size_bytes: u64,
    pub modified_sec: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildLogEvent {
    pub line: String,
    pub is_error: bool,
    pub finished: bool,
    pub success: Option<bool>,
}

/// A:\〜Z:\ から INFO_UF2.TXT が存在するブートローダードライブを検出する
pub fn detect_uf2_drives() -> Vec<Uf2DriveInfo> {
    let mut found = Vec::new();
    for letter in b'D'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        let info_path = Path::new(&root).join("INFO_UF2.TXT");
        if let Ok(content) = fs::read_to_string(&info_path) {
            let mut model = String::new();
            let mut board_id = String::new();
            for line in content.lines() {
                if let Some(v) = line.strip_prefix("Model:") {
                    model = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("Board-ID:") {
                    board_id = v.trim().to_string();
                }
            }
            found.push(Uf2DriveInfo {
                drive_root: root,
                model,
                board_id,
            });
        }
    }
    found
}

/// firmware/zmk-config/out/*.uf2 の成果物一覧を返す
pub fn list_uf2_artifacts(config_root: &Path) -> Vec<Uf2Artifact> {
    let out_dir = config_root.join("out");
    let Ok(entries) = fs::read_dir(&out_dir) else {
        return Vec::new();
    };

    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("uf2") {
            if let Ok(meta) = entry.metadata() {
                let modified_sec = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                list.push(Uf2Artifact {
                    name: entry.file_name().to_string_lossy().to_string(),
                    size_bytes: meta.len(),
                    modified_sec,
                });
            }
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// 指定 UF2 をブートローダードライブへ書き込む
pub fn flash_uf2(config_root: &Path, uf2_name: &str, drive_root: &str) -> Result<String, String> {
    // パストラバーサル防止
    if uf2_name.contains('\\') || uf2_name.contains('/') || uf2_name.contains("..") {
        return Err("不正なファイル名です。".into());
    }
    let src = config_root.join("out").join(uf2_name);
    if !src.exists() {
        return Err(format!("UF2 ファイルが見つかりません: {}", src.display()));
    }

    let info_file = PathBuf::from(drive_root).join("INFO_UF2.TXT");
    if !info_file.exists() {
        return Err(format!(
            "ドライブ {drive_root} は UF2 ブートローダーではありません。"
        ));
    }

    let dst = PathBuf::from(drive_root).join(uf2_name);
    fs::copy(&src, &dst).map_err(|e| format!("UF2 書き込みに失敗しました: {e}"))?;

    // 自動再起動による切断を軽く待機
    std::thread::sleep(std::time::Duration::from_millis(1200));
    Ok(format!("{uf2_name} を {drive_root} に書き込みました。"))
}

/// build.ps1 を非同期実行し、ログをリアルタイムに UI へ配信する
pub async fn run_build(
    app: AppHandle,
    config_root: PathBuf,
    shields: Vec<String>,
) -> Result<(), String> {
    let script = config_root.join("build.ps1");
    if !script.exists() {
        return Err(format!("build.ps1 が見つかりません: {}", script.display()));
    }
    if shields.is_empty() {
        return Err("ビルド対象のシールドが指定されていません。".into());
    }

    // シールド名は英数字とアンダースコアのみ許可
    for sh in &shields {
        if !sh.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("不正なシールド名です: {sh}"));
        }
    }

    let shield_arr = shields
        .iter()
        .map(|s| format!("'{s}'"))
        .collect::<Vec<_>>()
        .join(",");
    let ps_cmd = format!(
        "& '{}' -Shields @({})",
        script.to_string_lossy().replace('\'', "''"),
        shield_arr
    );

    let _ = app.emit(
        "build-log",
        BuildLogEvent {
            line: format!("> pwsh -Command \"{ps_cmd}\""),
            is_error: false,
            finished: false,
            success: None,
        },
    );

    let mut child = Command::new("pwsh")
        .args(["-NoProfile", "-Command", &ps_cmd])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("pwsh の起動に失敗しました: {e}"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let app_out = app.clone();
    let t_out = tokio::spawn(async move {
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = app_out.emit(
                    "build-log",
                    BuildLogEvent {
                        line,
                        is_error: false,
                        finished: false,
                        success: None,
                    },
                );
            }
        }
    });

    let app_err = app.clone();
    let t_err = tokio::spawn(async move {
        if let Some(err) = stderr {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = app_err.emit(
                    "build-log",
                    BuildLogEvent {
                        line,
                        is_error: true,
                        finished: false,
                        success: None,
                    },
                );
            }
        }
    });

    let status = child
        .wait()
        .await
        .map_err(|e| format!("ビルド待機エラー: {e}"))?;
    let _ = t_out.await;
    let _ = t_err.await;

    let ok = status.success();
    let _ = app.emit(
        "build-log",
        BuildLogEvent {
            line: if ok {
                "Build completed successfully.".into()
            } else {
                format!("Build failed with exit code {:?}.", status.code())
            },
            is_error: !ok,
            finished: true,
            success: Some(ok),
        },
    );

    if ok {
        Ok(())
    } else {
        Err("ビルドに失敗しました。ログを確認してください。".into())
    }
}
