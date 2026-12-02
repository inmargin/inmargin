// Updates: the app asks the newest GitHub release (its latest.json, signed with the release key that tauri.conf.json's
// public key checks) at start and every few hours. A newer version shows in the menu and in Settings; installing it
// downloads it, checks the signature, puts it in place and restarts. Dev builds never update themselves.
use crate::config;
use std::sync::Mutex;
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// The newer version found, if any.
static AVAILABLE: Mutex<Option<String>> = Mutex::new(None);

pub fn available() -> Option<String> {
    AVAILABLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

/// Asks once; true when a newer version is there.
pub async fn check(app: &AppHandle) -> anyhow::Result<bool> {
    let found = app.updater()?.check().await?;
    let version = found.map(|u| u.version);
    *AVAILABLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = version.clone();
    crate::show_update(app, version.as_deref());
    Ok(version.is_some())
}

pub fn spawn(app: AppHandle) {
    if config::DEV {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        loop {
            if let Err(e) = check(&app).await {
                eprintln!("update check: {e}");
            }
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    });
}

/// Downloads the newer version, checks its signature, installs it and restarts (Windows: its installer, unattended).
pub async fn install(app: AppHandle) -> anyhow::Result<()> {
    let Some(u) = app.updater()?.check().await? else { anyhow::bail!("InMargin is up to date") };
    crate::show_update_progress(&app, &u.version);
    u.download_and_install(|_, _| {}, || {}).await?;
    app.restart();
}
