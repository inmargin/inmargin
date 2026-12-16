// Updates: the app asks the newest GitHub release (its latest.json, signed with the release key that tauri.conf.json's
// public key checks) at start and every few hours. A newer version is offered in a small card at the corner of
// the screen, and shows in the menu and in Settings; installing it downloads it, checks the signature, puts it in place and restarts. Dev builds never update themselves.
use crate::config;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// The newer version found, if any.
static AVAILABLE: Mutex<Option<String>> = Mutex::new(None);

pub fn available() -> Option<String> {
    AVAILABLE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

/// The version they said "not now" to, and until when the card doesn't offer it again.
static LATER: Mutex<Option<(String, SystemTime)>> = Mutex::new(None);
const LATER_FOR: Duration = Duration::from_secs(24 * 3600);

/// The version to offer in the card now.
pub fn offered() -> Option<String> {
    let v = available()?;
    let later = LATER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let wait = later.as_ref().is_some_and(|(l, until)| *l == v && SystemTime::now() < *until);
    (!wait).then_some(v)
}

pub fn later() {
    *LATER.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = available().map(|v| (v, SystemTime::now() + LATER_FOR));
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
            if offered().is_some() {
                crate::show_update_card(&app);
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
