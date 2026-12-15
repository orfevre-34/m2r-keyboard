//! GitHub Releases から M2R Console の最新バージョンを確認し、
//! Windows (.exe) / macOS (.dmg) インストーラをダウンロードして自動上書き更新・再起動する。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const GITHUB_REPO: &str = "orfevre-34/m2r-keyboard";
const GITHUB_API_LATEST: &str =
    "https://api.github.com/repos/orfevre-34/m2r-keyboard/releases/latest";
const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/orfevre-34/m2r-keyboard/releases/download/";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub tag_name: Option<String>,
    pub has_update: bool,
    pub release_url: Option<String>,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub installer_name: Option<String>,
    pub installer_url: Option<String>,
    pub installer_size: Option<u64>,
    pub status_message: String,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// セマンティックバージョン文字列 ("v0.1.2" / "0.1.2-rc.1") から (major, minor, patch, is_prerelease) を抽出する
fn parse_semver(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, !p.is_empty()),
        None => (trimmed, false),
    };
    let core = core.split('+').next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch, pre))
}

/// `latest` が `current` より新しいバージョンなら true を返す
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let Some((c_maj, c_min, c_pat, c_pre)) = parse_semver(current) else {
        return false;
    };
    let Some((l_maj, l_min, l_pat, l_pre)) = parse_semver(latest) else {
        return false;
    };
    match (l_maj, l_min, l_pat).cmp(&(c_maj, c_min, c_pat)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        // 同じ数字なら、プレリリース → 正式版 のみ新しいとみなす
        std::cmp::Ordering::Equal => c_pre && !l_pre,
    }
}

#[cfg(windows)]
const CURL_BIN: &str = "curl.exe";
#[cfg(not(windows))]
const CURL_BIN: &str = "curl";

fn is_supported_installer_ext(lower: &str) -> bool {
    #[cfg(windows)]
    {
        lower.ends_with(".exe")
    }
    #[cfg(target_os = "macos")]
    {
        lower.ends_with(".dmg")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        lower.ends_with(".exe") || lower.ends_with(".dmg")
    }
}

/// ダウンロード先 URL が公式リポジトリのリリース資産 (.exe / .dmg) であることを検証する
pub fn validate_installer_url(url: &str) -> Result<(), String> {
    if !url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err("許可されていないダウンロード元 URL です。".into());
    }
    let lower = url.to_ascii_lowercase();
    if !is_supported_installer_ext(&lower) {
        return Err("この OS 向けのインストーラ URL ではありません。".into());
    }
    if url.contains("..") || url.contains('"') || url.contains('\'') || url.contains('`') {
        return Err("インストーラ URL に不正な文字が含まれています。".into());
    }
    Ok(())
}

/// ファイル名を安全なベース名に正規化する
fn sanitize_installer_name(name: &str) -> Result<String, String> {
    let base = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "不正なインストーラファイル名です。".to_string())?;
    if base.is_empty()
        || !is_supported_installer_ext(&base.to_ascii_lowercase())
        || base.contains("..")
        || base.contains('\\')
        || base.contains('/')
    {
        return Err("不正なインストーラファイル名です。".into());
    }
    Ok(base.to_string())
}

fn select_platform_installer(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    #[cfg(windows)]
    {
        assets
            .iter()
            .find(|a| {
                let low = a.name.to_ascii_lowercase();
                low.ends_with("-setup.exe") && validate_installer_url(&a.browser_download_url).is_ok()
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let low = a.name.to_ascii_lowercase();
                    low.ends_with(".exe") && validate_installer_url(&a.browser_download_url).is_ok()
                })
            })
    }
    #[cfg(target_os = "macos")]
    {
        let arch_patterns: &[&str] = if cfg!(target_arch = "aarch64") {
            &["aarch64.dmg", "arm64.dmg", "universal.dmg"]
        } else {
            &["x64.dmg", "x86_64.dmg", "universal.dmg"]
        };
        for pat in arch_patterns {
            if let Some(found) = assets.iter().find(|a| {
                let low = a.name.to_ascii_lowercase();
                low.ends_with(pat) && validate_installer_url(&a.browser_download_url).is_ok()
            }) {
                return Some(found);
            }
        }
        assets.iter().find(|a| {
            let low = a.name.to_ascii_lowercase();
            low.ends_with(".dmg") && validate_installer_url(&a.browser_download_url).is_ok()
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = assets;
        None
    }
}

/// GitHub Releases latest JSON を AppUpdateInfo に変換する
pub fn parse_github_release_json(json: &str, current: &str) -> Result<AppUpdateInfo, String> {
    let rel: GithubRelease =
        serde_json::from_str(json).map_err(|e| format!("リリース情報の解析に失敗: {e}"))?;

    let latest_ver = rel
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    let installer = select_platform_installer(&rel.assets);

    let has_update = is_newer_version(current, &latest_ver);
    let release_notes = rel
        .body
        .unwrap_or_default()
        .trim()
        .chars()
        .take(2000)
        .collect::<String>();

    let status_message = if has_update {
        if installer.is_some() {
            format!("新しいバージョン v{latest_ver} が利用可能です。")
        } else {
            format!("v{latest_ver} が公開されていますが、この OS 向けのインストーラが見つかりません。")
        }
    } else {
        format!("最新バージョン (v{current}) を使用中です。")
    };

    Ok(AppUpdateInfo {
        current_version: current.to_string(),
        latest_version: Some(latest_ver),
        tag_name: Some(rel.tag_name),
        has_update,
        release_url: Some(rel.html_url),
        release_notes,
        published_at: rel.published_at,
        installer_name: installer.map(|a| a.name.clone()),
        installer_url: installer.map(|a| a.browser_download_url.clone()),
        installer_size: installer.map(|a| a.size),
        status_message,
    })
}

/// GitHub Releases の最新バージョンを確認する
pub async fn check_app_update() -> Result<AppUpdateInfo, String> {
    let current = current_version();
    let user_agent = format!("m2r-console/{current}");

    let mut cmd = tokio::process::Command::new(CURL_BIN);
    cmd.args([
        "-sSL",
        "--max-time",
        "15",
        "-w",
        "\n%{http_code}",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        &format!("User-Agent: {user_agent}"),
        GITHUB_API_LATEST,
    ]);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("GitHub への接続に失敗しました: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("更新確認に失敗しました: {}", stderr.trim()));
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let (body, status_str) = raw
        .rsplit_once('\n')
        .ok_or_else(|| "GitHub からの応答形式が不正です。".to_string())?;
    let status_code = status_str.trim().parse::<u16>().unwrap_or(0);

    if status_code == 404 {
        return Ok(AppUpdateInfo {
            current_version: current.to_string(),
            latest_version: None,
            tag_name: None,
            has_update: false,
            release_url: Some(format!("https://github.com/{GITHUB_REPO}/releases")),
            release_notes: String::new(),
            published_at: None,
            installer_name: None,
            installer_url: None,
            installer_size: None,
            status_message: "GitHub Releases にまだリリースが公開されていません。".into(),
        });
    }

    if status_code != 200 {
        return Err(format!(
            "GitHub API がエラーを返しました (HTTP {status_code})"
        ));
    }

    parse_github_release_json(body, current)
}

/// インストーラを一時フォルダへダウンロードする
pub async fn download_installer(
    installer_url: &str,
    installer_name: &str,
) -> Result<PathBuf, String> {
    validate_installer_url(installer_url)?;
    let safe_name = sanitize_installer_name(installer_name)?;

    let dir = std::env::temp_dir().join("m2r-console-update");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("一時フォルダの作成に失敗しました: {e}"))?;
    let dst = dir.join(&safe_name);
    let _ = std::fs::remove_file(&dst);
    let dst_str = dst
        .to_str()
        .ok_or_else(|| "一時パスの変換に失敗しました。".to_string())?;

    let user_agent = format!("m2r-console/{}", current_version());
    let mut cmd = tokio::process::Command::new(CURL_BIN);
    cmd.args([
        "-fsSL",
        "--max-time",
        "180",
        "-H",
        &format!("User-Agent: {user_agent}"),
        "-o",
        dst_str,
        installer_url,
    ]);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("インストーラのダウンロード起動に失敗しました: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = std::fs::remove_file(&dst);
        return Err(format!(
            "インストーラのダウンロードに失敗しました: {}",
            stderr.trim()
        ));
    }

    let meta = std::fs::metadata(&dst)
        .map_err(|e| format!("ダウンロード済みファイルの確認に失敗しました: {e}"))?;
    if meta.len() < 100 * 1024 {
        let _ = std::fs::remove_file(&dst);
        return Err("ダウンロードされたインストーラのサイズが不正です。".into());
    }

    #[cfg(windows)]
    {
        use std::io::Read;
        let mut head = [0u8; 2];
        let ok_pe = std::fs::File::open(&dst)
            .and_then(|mut f| f.read_exact(&mut head))
            .is_ok()
            && head == *b"MZ";
        if !ok_pe {
            let _ = std::fs::remove_file(&dst);
            return Err("ダウンロードされたファイルが有効な Windows インストーラではありません。".into());
        }
    }

    Ok(dst)
}

#[cfg(any(windows, test))]
fn build_windows_update_script(
    pid: u32,
    installer_path: &Path,
    default_installed: &Path,
    current_exe: &Path,
    log_path: &Path,
) -> String {
    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    // Windows PowerShell 5.1 で非 ASCII パスが文字化けしないよう UTF-8 BOM を先頭に付与する
    format!(
        "\u{FEFF}$ErrorActionPreference = 'Continue'
$log = '{log}'
function Write-Log([string]$msg) {{
  try {{
    Add-Content -Path $log -Value \"$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $msg\" -Encoding UTF8
  }} catch {{}}
}}
Write-Log '=== M2R Console updater started (pid={pid}) ==='
Write-Log 'installer={installer}'
Write-Log 'current={current}'

$targetPid = {pid}
for ($i = 0; $i -lt 50; $i++) {{
  if (-not (Get-Process -Id $targetPid -ErrorAction SilentlyContinue)) {{ break }}
  Start-Sleep -Milliseconds 200
}}

# 親プロセスや別インスタンスが残っていると NSIS のファイル上書きが失敗するため確実に終了させる
$remaining = Get-Process -Name 'm2r-console' -ErrorAction SilentlyContinue
if ($remaining) {{
  Write-Log ('Force stopping remaining m2r-console process(es): ' + (($remaining | Select-Object -ExpandProperty Id) -join ','))
  $remaining | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 600
}}

$exitCode = -1
try {{
  $p = Start-Process -FilePath '{installer}' -ArgumentList @('/S', '/UPDATE') -Wait -PassThru
  $exitCode = $p.ExitCode
  Write-Log \"NSIS silent (/S /UPDATE) exitCode=$exitCode\"
}} catch {{
  Write-Log \"NSIS silent launch failed: $($_.Exception.Message)\"
}}

if ($exitCode -ne 0) {{
  Get-Process -Name 'm2r-console' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
  try {{
    $p2 = Start-Process -FilePath '{installer}' -ArgumentList @('/P', '/UPDATE') -Wait -PassThru
    $exitCode = $p2.ExitCode
    Write-Log \"NSIS passive fallback (/P /UPDATE) exitCode=$exitCode\"
  }} catch {{
    Write-Log \"NSIS passive fallback failed: $($_.Exception.Message)\"
  }}
}}

# NSIS が実際に書き込んだインストール先をレジストリから優先解決する
$relaunch = ''
try {{
  $regDir = (Get-ItemProperty -Path 'HKCU:\\Software\\m2r\\M2R Console' -ErrorAction SilentlyContinue).'(default)'
  if ($regDir) {{
    $cand = Join-Path $regDir 'm2r-console.exe'
    if (Test-Path $cand) {{ $relaunch = $cand }}
  }}
}} catch {{}}
if (-not $relaunch -and (Test-Path '{installed}')) {{ $relaunch = '{installed}' }}
if (-not $relaunch -and (Test-Path '{current}')) {{ $relaunch = '{current}' }}

if ($relaunch) {{
  $ver = ''
  try {{ $ver = (Get-Item $relaunch).VersionInfo.FileVersion }} catch {{}}
  Write-Log \"Relaunching: $relaunch (FileVersion=$ver)\"
  Start-Process -FilePath $relaunch
}} else {{
  Write-Log 'No relaunch target found.'
}}

if ($exitCode -eq 0) {{
  Remove-Item -Force '{installer}' -ErrorAction SilentlyContinue
}}
Write-Log '=== M2R Console updater finished ==='
",
        pid = pid,
        log = esc(log_path),
        installer = esc(installer_path),
        installed = esc(default_installed),
        current = esc(current_exe),
    )
}

#[cfg(any(target_os = "macos", test))]
fn resolve_macos_target_app(current_exe: &Path) -> PathBuf {
    let default_app = PathBuf::from("/Applications/M2R Console.app");
    let exe_str = current_exe.to_string_lossy();
    // App Translocation や DMG マウント領域など読み取り専用パスから起動している場合は /Applications を使う
    if exe_str.contains("/AppTranslocation/") || exe_str.starts_with("/Volumes/") {
        return default_app;
    }
    current_exe
        .ancestors()
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        .map(PathBuf::from)
        .unwrap_or(default_app)
}

/// 現在のプロセス終了後に NSIS インストーラをサイレント実行し、更新後のアプリを自動再起動するヘルパーを起動する
#[cfg(windows)]
pub fn spawn_silent_installer_and_relaunch(installer_path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let pid = std::process::id();
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("現在の実行ファイルパスを取得できません: {e}"))?;

    let default_installed = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|d| d.join("M2R Console").join("m2r-console.exe"))
        .unwrap_or_else(|| current_exe.clone());

    let parent_dir = installer_path
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let script_path = parent_dir.join("apply-update.ps1");
    let log_path = parent_dir.join("update.log");

    let script = build_windows_update_script(
        pid,
        installer_path,
        &default_installed,
        &current_exe,
        &log_path,
    );
    std::fs::write(&script_path, script)
        .map_err(|e| format!("更新スクリプトの作成に失敗しました: {e}"))?;

    // CREATE_NO_WINDOW と DETACHED_PROCESS は相互排他のため、CREATE_NEW_PROCESS_GROUP を組み合わせる
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script_path)
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map_err(|e| format!("アップデーターの起動に失敗しました: {e}"))?;

    Ok(())
}

#[cfg(target_os = "macos")]
pub fn spawn_silent_installer_and_relaunch(installer_path: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("現在の実行ファイルパスを取得できません: {e}"))?;
    let target_app = resolve_macos_target_app(&current_exe);

    let script_path = installer_path
        .parent()
        .unwrap_or_else(|| Path::new("/tmp"))
        .join("apply-update.sh");

    let script = r#"#!/bin/sh
LOG="/tmp/m2r-console-update.log"
exec >>"$LOG" 2>&1
echo "=== M2R Console updater started ($(date)) ==="
PID="$1"
DMG="$2"
TARGET_APP="$3"
MNT="$(mktemp -d /tmp/m2r-update-mnt.XXXXXX)"
STAGE="$(mktemp -d /tmp/m2r-update-stage.XXXXXX)"

i=0
while [ "$i" -lt 50 ]; do
  if ! kill -0 "$PID" 2>/dev/null; then
    break
  fi
  sleep 0.2
  i=$((i + 1))
done
if kill -0 "$PID" 2>/dev/null; then
  kill -9 "$PID" 2>/dev/null || true
  sleep 0.3
fi

UPDATED=0
if yes | hdiutil attach "$DMG" -nobrowse -readonly -noverify -mountpoint "$MNT" >/dev/null 2>&1; then
  SRC_APP="$(find "$MNT" -maxdepth 2 -name '*.app' -print -quit)"
  echo "SRC_APP=$SRC_APP TARGET_APP=$TARGET_APP"
  if [ -n "$SRC_APP" ] && [ -d "$SRC_APP" ]; then
    STAGED_APP="$STAGE/$(basename "$TARGET_APP")"
    if ditto "$SRC_APP" "$STAGED_APP"; then
      if rm -rf "$TARGET_APP" && mv "$STAGED_APP" "$TARGET_APP"; then
        xattr -dr com.apple.quarantine "$TARGET_APP" 2>/dev/null || true
        UPDATED=1
        echo "Updated successfully"
      else
        echo "Failed to replace $TARGET_APP"
      fi
    else
      echo "Failed to stage app from DMG"
    fi
  else
    echo "No .app bundle found in DMG"
  fi
  hdiutil detach "$MNT" -quiet 2>/dev/null || hdiutil detach "$MNT" -force -quiet 2>/dev/null || true
else
  echo "hdiutil attach failed for $DMG"
fi
rm -rf "$STAGE" 2>/dev/null || true
rmdir "$MNT" 2>/dev/null || true
if [ "$UPDATED" -eq 1 ]; then
  rm -f "$DMG"
fi
if [ -d "$TARGET_APP" ]; then
  open -n "$TARGET_APP"
fi
echo "=== M2R Console updater finished (UPDATED=$UPDATED) ==="
"#;

    std::fs::write(&script_path, script)
        .map_err(|e| format!("更新スクリプトの作成に失敗しました: {e}"))?;

    // 親プロセス終了時のシグナルで途中停止しないよう nohup 経由でデタッチ起動する
    std::process::Command::new("/usr/bin/nohup")
        .arg("/bin/sh")
        .arg(&script_path)
        .arg(pid.to_string())
        .arg(installer_path)
        .arg(&target_app)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("アップデーターの起動に失敗しました: {e}"))?;

    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn spawn_silent_installer_and_relaunch(_installer_path: &Path) -> Result<(), String> {
    Err("自動アップデートはこのプラットフォームに未対応です。".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_multi_digit_and_prerelease() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.9", "0.1.10"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.2.0", "0.2.0-beta.1"));
    }

    #[test]
    fn installer_url_validation_allows_only_official_repo_installer() {
        #[cfg(windows)]
        let valid = "https://github.com/orfevre-34/m2r-keyboard/releases/download/v0.2.0/M2R%20Console_0.2.0_x64-setup.exe";
        #[cfg(target_os = "macos")]
        let valid = "https://github.com/orfevre-34/m2r-keyboard/releases/download/v0.2.0/M2R%20Console_0.2.0_aarch64.dmg";
        #[cfg(not(any(windows, target_os = "macos")))]
        let valid = "https://github.com/orfevre-34/m2r-keyboard/releases/download/v0.2.0/M2R%20Console_0.2.0_x64-setup.exe";

        assert!(validate_installer_url(valid).is_ok());
        assert!(validate_installer_url(
            "https://github.com/orfevre-34/m2r-keyboard/releases/download/v0.2.0/m2r_right.uf2"
        )
        .is_err());
        assert!(validate_installer_url("https://evil.example.com/setup.exe").is_err());
        assert!(validate_installer_url("https://evil.example.com/setup.dmg").is_err());
    }

    #[test]
    fn parse_release_selects_platform_installer_and_ignores_uf2() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/orfevre-34/m2r-keyboard/releases/tag/v0.2.0",
            "body": "Fix trackball cold-boot and Studio save",
            "published_at": "2026-12-13T12:00:00Z",
            "assets": [
                {
                    "name": "m2r_left.uf2",
                    "browser_download_url": "https://github.com/orfevre-34/m2r-keyboard/releases/download/v0.2.0/m2r_left.uf2",
                    "size": 500000
                },
                {
                    "name": "M2R Console_0.2.0_x64-setup.exe",
                    "browser_download_url": "https://github.com/orfevre-34/m2r-keyboard/releases/download/v0.2.0/M2R%20Console_0.2.0_x64-setup.exe",
                    "size": 1750000
                },
                {
                    "name": "M2R Console_0.2.0_aarch64.dmg",
                    "browser_download_url": "https://github.com/orfevre-34/m2r-keyboard/releases/download/v0.2.0/M2R%20Console_0.2.0_aarch64.dmg",
                    "size": 3200000
                },
                {
                    "name": "M2R Console_0.2.0_x64.dmg",
                    "browser_download_url": "https://github.com/orfevre-34/m2r-keyboard/releases/download/v0.2.0/M2R%20Console_0.2.0_x64.dmg",
                    "size": 3300000
                }
            ]
        }"#;
        let info = parse_github_release_json(json, "0.1.0").expect("parse ok");
        assert!(info.has_update);
        assert_eq!(info.latest_version.as_deref(), Some("0.2.0"));
        #[cfg(windows)]
        {
            assert_eq!(
                info.installer_name.as_deref(),
                Some("M2R Console_0.2.0_x64-setup.exe")
            );
            assert_eq!(info.installer_size, Some(1750000));
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            assert_eq!(
                info.installer_name.as_deref(),
                Some("M2R Console_0.2.0_aarch64.dmg")
            );
            assert_eq!(info.installer_size, Some(3200000));
        }
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        {
            assert_eq!(
                info.installer_name.as_deref(),
                Some("M2R Console_0.2.0_x64.dmg")
            );
            assert_eq!(info.installer_size, Some(3300000));
        }
    }

    #[test]
    fn windows_update_script_has_bom_and_update_flags() {
        let s = build_windows_update_script(
            1234,
            Path::new(r"C:\Temp\M2R.Console_0.5.5_x64-setup.exe"),
            Path::new(r"C:\Users\テスト\AppData\Local\M2R Console\m2r-console.exe"),
            Path::new(r"C:\Users\テスト\AppData\Local\M2R Console\m2r-console.exe"),
            Path::new(r"C:\Temp\update.log"),
        );
        assert!(s.starts_with('\u{FEFF}'));
        assert!(s.contains("@('/S', '/UPDATE')"));
        assert!(s.contains("@('/P', '/UPDATE')"));
        assert!(s.contains("Stop-Process -Force"));
        assert!(s.contains(r"HKCU:\Software\m2r\M2R Console"));
    }

    #[test]
    fn macos_target_app_falls_back_from_translocation_and_volumes() {
        assert_eq!(
            resolve_macos_target_app(Path::new(
                "/private/var/folders/xx/yy/T/AppTranslocation/ABC/d/M2R Console.app/Contents/MacOS/m2r-console"
            )),
            PathBuf::from("/Applications/M2R Console.app")
        );
        assert_eq!(
            resolve_macos_target_app(Path::new(
                "/Volumes/M2R Console/M2R Console.app/Contents/MacOS/m2r-console"
            )),
            PathBuf::from("/Applications/M2R Console.app")
        );
        assert_eq!(
            resolve_macos_target_app(Path::new(
                "/Applications/M2R Console.app/Contents/MacOS/m2r-console"
            )),
            PathBuf::from("/Applications/M2R Console.app")
        );
    }
}
