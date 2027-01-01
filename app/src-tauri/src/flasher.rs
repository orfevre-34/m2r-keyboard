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

fn parse_uf2_drive(root: &Path) -> Option<Uf2DriveInfo> {
    let info_path = root.join("INFO_UF2.TXT");
    let content = fs::read_to_string(&info_path).ok()?;
    let mut model = String::new();
    let mut board_id = String::new();
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("Model:") {
            model = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Board-ID:") {
            board_id = v.trim().to_string();
        }
    }
    Some(Uf2DriveInfo {
        drive_root: root.to_string_lossy().to_string(),
        model,
        board_id,
    })
}

/// INFO_UF2.TXT が存在するブートローダードライブを検出する（Windows: D:\〜Z:\ / macOS: /Volumes/*）
pub fn detect_uf2_drives() -> Vec<Uf2DriveInfo> {
    let mut found = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'D'..=b'Z' {
            let root = format!("{}:\\", letter as char);
            if let Some(info) = parse_uf2_drive(Path::new(&root)) {
                found.push(info);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if let Some(info) = parse_uf2_drive(&p) {
                        found.push(info);
                    }
                }
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for base in ["/media", "/run/media"] {
            if let Ok(users) = fs::read_dir(base) {
                for u in users.flatten() {
                    if let Ok(vols) = fs::read_dir(u.path()) {
                        for v in vols.flatten() {
                            if let Some(info) = parse_uf2_drive(&v.path()) {
                                found.push(info);
                            }
                        }
                    }
                }
            }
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

#[cfg(not(windows))]
fn find_docker_binary() -> String {
    let candidates = [
        "/opt/homebrew/bin/docker",
        "/usr/local/bin/docker",
        "/Applications/Docker.app/Contents/Resources/bin/docker",
    ];
    for c in candidates {
        if Path::new(c).exists() {
            return c.to_string();
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        for dir in [".orbstack/bin/docker", ".docker/bin/docker"] {
            let bin = PathBuf::from(&home).join(dir);
            if bin.is_file() {
                return bin.to_string_lossy().to_string();
            }
        }
    }
    "docker".to_string()
}

#[cfg(not(windows))]
fn docker_path(binary: &str) -> std::ffi::OsString {
    // Finder から起動した場合も Docker CLI が認証用の補助コマンドを実行できるようにします。
    let original = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = Vec::new();
    if let Some(dir) = Path::new(binary).parent().filter(|p| p.is_absolute()) {
        dirs.push(dir.to_path_buf());
    }
    #[cfg(target_os = "macos")]
    dirs.push(PathBuf::from(
        "/Applications/Docker.app/Contents/Resources/bin",
    ));
    dirs.extend(std::env::split_paths(&original));
    std::env::join_paths(dirs).unwrap_or(original)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerIssue {
    message: String,
    detail: String,
    can_start: bool,
}

fn docker_issue(detail: String, desktop: bool, missing: bool) -> DockerIssue {
    let text = detail.to_lowercase();
    let unreachable = [
        "docker.sock",
        "cannot connect to the docker daemon",
        "failed to connect to the docker api",
        "dockerdesktoplinuxengine",
        "docker_engine",
        "connection refused",
    ]
    .iter()
    .any(|s| text.contains(s));
    let denied = text.contains("permission denied") || text.contains("access is denied");
    let can_start = desktop && unreachable && !denied && !missing;
    let message = if missing {
        "Docker が見つかりません。Docker Desktop をインストールして起動してください。"
    } else if denied {
        "Docker への接続が拒否されました。Docker のアクセス権を確認してください。"
    } else if can_start {
        "Docker に接続できません。Docker Desktop を起動すると、準備ができ次第ビルドを再開します。"
    } else if unreachable {
        "Docker に接続できません。Docker の起動状態と接続先を確認してから再試行してください。"
    } else {
        "Docker の状態を確認できませんでした。ビルドログを確認してください。"
    };
    DockerIssue {
        message: message.into(),
        detail,
        can_start,
    }
}

#[tauri::command]
pub async fn check_build_docker(start: bool) -> Result<(), DockerIssue> {
    use tokio::time::{sleep, timeout, Duration, Instant};
    #[cfg(windows)]
    let binary = "docker".to_string();
    #[cfg(not(windows))]
    let binary = find_docker_binary();
    let desktop = cfg!(target_os = "macos") && Path::new("/Applications/Docker.app").is_dir();
    #[cfg(target_os = "macos")]
    if start && desktop {
        let status = Command::new("/usr/bin/open")
            .args(["-g", "/Applications/Docker.app"])
            .status()
            .await;
        if !matches!(status, Ok(s) if s.success()) {
            return Err(DockerIssue {
                message: "Docker Desktop を起動できません。アプリケーションから開いて再試行してください。".into(),
                detail: format!("{status:?}"), can_start: false,
            });
        }
    }
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let mut cmd = Command::new(&binary);
        #[cfg(not(windows))]
        cmd.env("PATH", docker_path(&binary));
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.kill_on_drop(true)
            .args(["version", "--format", "{{.Server.Version}}"]);
        let issue = match timeout(Duration::from_secs(5), cmd.output()).await {
            Ok(Ok(out)) if out.status.success() => return Ok(()),
            Ok(Ok(out)) => docker_issue(
                String::from_utf8_lossy(&out.stderr).trim().into(),
                desktop,
                false,
            ),
            Ok(Err(e)) => {
                return Err(docker_issue(
                    e.to_string(),
                    desktop,
                    e.kind() == std::io::ErrorKind::NotFound,
                ))
            }
            Err(_) => DockerIssue {
                message: "Docker の応答がありません。起動状態を確認してください。".into(),
                detail: "docker version が5秒以内に完了しませんでした。".into(),
                can_start: desktop,
            },
        };
        if !start || !desktop || !issue.can_start {
            return Err(issue);
        }
        if Instant::now() >= deadline {
            return Err(DockerIssue {
                message: "Docker の起動を確認できません。Docker Desktop で初期設定やエラーを確認してから再試行してください。".into(),
                can_start: false, ..issue
            });
        }
        sleep(Duration::from_secs(2)).await;
    }
}

/// ビルドの間、ターミナルの窓を開かない
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// ログを 1 行読む。UTF-8 でない文字があっても、そこで読み取りを止めない
async fn next_log_line<R: tokio::io::AsyncBufRead + Unpin>(reader: &mut R) -> Option<String> {
    let mut buf = Vec::new();
    match reader.read_until(b'\n', &mut buf).await {
        Ok(n) if n > 0 => {
            let line = String::from_utf8_lossy(&buf);
            Some(line.trim_end_matches(['\r', '\n']).to_string())
        }
        _ => None,
    }
}

/// Docker ビルドを非同期実行し、ログをリアルタイムに UI へ配信する
pub async fn run_build(
    app: AppHandle,
    config_root: PathBuf,
    shields: Vec<String>,
) -> Result<(), String> {
    if shields.is_empty() {
        return Err("ビルド対象のシールドが指定されていません。".into());
    }

    // シールド名は英数字とアンダースコアのみ許可
    for sh in &shields {
        if !sh.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("不正なシールド名です: {sh}"));
        }
    }

    // 左右は Bluetooth と 2.4GHz ドングルの両方に対応させる
    let rf_dir = crate::settings::rf_build_dir();
    let warning = crate::zmk_config::prepare_rf_build(&config_root, &rf_dir)?;
    if let Some(line) = warning.filter(|_| shields.iter().any(|s| s == "m2r_right")) {
        let _ = app.emit(
            "build-log",
            BuildLogEvent { line, is_error: true, finished: false, success: None },
        );
    }

    #[cfg(windows)]
    let mut child = {
        // 古い zmk-config フォルダでもビルドできるよう、同梱の build.ps1 を使う
        let quote = |p: PathBuf| p.to_string_lossy().replace('\'', "''");
        let shield_arr = shields
            .iter()
            .map(|s| format!("'{s}'"))
            .collect::<Vec<_>>()
            .join(",");
        // 画面のない pwsh は既定の文字コードが UTF-8 とは限らないので、日本語のメッセージのために指定する
        let ps_cmd = format!(
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; & '{}' -Console -ConfigRoot '{}' -RfModule '{}' -Shields @({})",
            quote(rf_dir.join("build.ps1")),
            quote(config_root.clone()),
            quote(rf_dir.join("m2r-rf")),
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

        Command::new("pwsh")
            .args(["-NoProfile", "-Command", &ps_cmd])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("pwsh の起動に失敗しました: {e}"))?
    };

    #[cfg(not(windows))]
    let mut child = {
        let config_dir = config_root.join("config");
        if !config_dir.exists() {
            return Err(format!("config フォルダが見つかりません: {}", config_dir.display()));
        }
        let out_dir = config_root.join("out");
        fs::create_dir_all(&out_dir)
            .map_err(|e| format!("out フォルダの作成に失敗しました: {e}"))?;

        let docker_bin = find_docker_binary();
        let volume = "m2r-zmk-config-ws";
        let image = "zmkfirmware/zmk-build-arm:stable";
        let board = "xiao_ble//zmk";
        let shields_arg = shields.join(" ");

        let sh_script = format!(
            r#"set -euo pipefail
DOCKER_BIN="$1"
CONFIG_DIR="$2"
OUT_DIR="$3"
RF_DIR="$4"
VOLUME="{volume}"
IMAGE="{image}"
BOARD="{board}"

"$DOCKER_BIN" volume create "$VOLUME" >/dev/null

echo "[1/2] ビルド環境を準備しています。初回は数 GB のダウンロードに時間がかかります。"
"$DOCKER_BIN" run --rm \
  -v "$CONFIG_DIR:/ws/config:ro" \
  -v "$OUT_DIR:/out" \
  -v "$VOLUME:/ws" \
  -w /ws \
  "$IMAGE" bash -euo pipefail -c '
    if [ ! -d /ws/.west ]; then west init -l /ws/config; fi
    west update
  '

for shield in {shields_arg}; do
  side="${{shield#m2r_}}"
  if [ "$shield" = "settings_reset" ]; then
    out_name="settings_reset.uf2"
    modules="/ws/config/m2r-layer-notify"
    extra=""
  else
    out_name="m2r_${{side}}.uf2"
    modules="/ws/config/m2r-layer-notify;/ws/m2r-rf"
    extra="-DEXTRA_DTC_OVERLAY_FILE=/ws/m2r-rf/m2r_rf.overlay"
  fi
  echo "[2/2] $shield をビルドしています ($out_name)"
  "$DOCKER_BIN" run --rm \
    -v "$CONFIG_DIR:/ws/config:ro" \
    -v "$OUT_DIR:/out" \
    -v "$VOLUME:/ws" \
    -v "$RF_DIR:/ws/m2r-rf:ro" \
    -w /ws \
    "$IMAGE" bash -euo pipefail -c "
      west zephyr-export >/dev/null
      west build -p always -s zmk/app -d /ws/build/$side -b '$BOARD' -- \
        -DSHIELD=$shield \
        -DZMK_CONFIG=/ws/config \
        '-DZMK_EXTRA_MODULES=$modules' $extra
      cp /ws/build/$side/zephyr/zmk.uf2 /out/$out_name
    "
done
ls -lh "$OUT_DIR"/*.uf2
"#
        );

        let _ = app.emit(
            "build-log",
            BuildLogEvent {
                line: format!("> {docker_bin} build ({shields_arg})"),
                is_error: false,
                finished: false,
                success: None,
            },
        );

        Command::new("/bin/bash")
            .env("PATH", docker_path(&docker_bin))
            .args([
                "-c",
                &sh_script,
                "--",
                &docker_bin,
                &config_dir.to_string_lossy(),
                &out_dir.to_string_lossy(),
                &rf_dir.join("m2r-rf").to_string_lossy(),
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("Docker ビルドの起動に失敗しました（Docker Desktop / OrbStack が起動しているか確認してください）: {e}"))?
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let app_out = app.clone();
    let t_out = tokio::spawn(async move {
        if let Some(out) = stdout {
            let mut reader = BufReader::new(out);
            while let Some(line) = next_log_line(&mut reader).await {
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
            let mut reader = BufReader::new(err);
            while let Some(line) = next_log_line(&mut reader).await {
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
                "ビルドが完了しました。".into()
            } else {
                status.code().map_or_else(|| "ビルドが中断されました。".into(), |code| format!("ビルドに失敗しました（終了コード {code}）。"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_start_is_only_offered_for_connection_errors() {
        let msg = "failed to connect to the docker API at unix:///home/test/.docker/run/docker.sock: no such file or directory";
        assert!(docker_issue(msg.into(), true, false).can_start);
        assert!(!docker_issue(msg.into(), false, false).can_start);
        assert!(!docker_issue("docker.sock: permission denied".into(), true, false).can_start);
        assert!(!docker_issue("not found".into(), false, true).can_start);
    }

    #[cfg(not(windows))]
    #[test]
    fn docker_helpers_are_available_even_with_spaces_in_the_path() {
        let path = docker_path("/Applications/Test App/bin/docker");
        assert_eq!(std::env::split_paths(&path).next().unwrap(), Path::new("/Applications/Test App/bin"));
    }

    #[test]
    fn log_lines_survive_invalid_utf8() {
        let mut reader = &b"a\r\n\r\n\x83\x8d\x83O\nend"[..];
        assert_eq!(tauri::async_runtime::block_on(next_log_line(&mut reader)).as_deref(), Some("a"));
        assert_eq!(tauri::async_runtime::block_on(next_log_line(&mut reader)).as_deref(), Some(""));
        assert!(tauri::async_runtime::block_on(next_log_line(&mut reader)).unwrap().contains('O'));
        assert_eq!(tauri::async_runtime::block_on(next_log_line(&mut reader)).as_deref(), Some("end"));
        assert_eq!(tauri::async_runtime::block_on(next_log_line(&mut reader)), None);
    }
}
