//! GitHub Releases の署名付き Tauri 更新。URL と署名は WebView から受け取らない。
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};

pub const GITHUB_REPO: &str = "orfevre-34/m2r-keyboard";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    latest_version: Option<String>,
    has_update: bool,
    release_url: String,
    release_notes: String,
    status_message: String,
}

async fn check(app: &AppHandle) -> Result<Option<Update>, String> {
    let updater = app
        .updater_builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| e.to_string())
}

pub async fn check_app_update(app: &AppHandle) -> Result<AppUpdateInfo, String> {
    let update = check(app).await?;
    let releases = format!("https://github.com/{GITHUB_REPO}/releases");
    Ok(match update {
        Some(update) => AppUpdateInfo {
            status_message: format!("v{} に更新できます。", update.version),
            release_url: format!("{releases}/tag/v{}", update.version),
            latest_version: Some(update.version),
            has_update: true,
            release_notes: update.body.unwrap_or_default(),
        },
        None => AppUpdateInfo {
            status_message: "最新版を使用しています。".into(),
            release_url: format!("{releases}/latest"),
            latest_version: None,
            has_update: false,
            release_notes: String::new(),
        },
    })
}

pub async fn install(app: &AppHandle, version: &str) -> Result<(), String> {
    // 確認後に別のリリースが公開されても、未確認の版はインストールしない。
    let update = check(app)
        .await?
        .filter(|u| u.version == version)
        .ok_or("更新内容が変わりました。もう一度更新を確認してください。")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    // Windows は NSIS が再起動するため、ここに到達しない。
    app.restart()
}
