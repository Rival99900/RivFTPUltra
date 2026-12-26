//! The app replaces itself with the last release. Each file is signed, and the key to check it is
//! in `tauri.conf.json`: a file from anywhere else is refused.

use std::sync::Arc;

use rivftp_core::{App, Error};
use serde_json::{Value, json};
use tauri::utils::config::BundleType;
use tauri::utils::platform::bundle_type;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

/// A portable copy or a system package is replaced by hand: the app then shows the page.
pub fn possible() -> bool {
    match bundle_type() {
        Some(BundleType::Nsis | BundleType::App | BundleType::Dmg) => true,
        Some(BundleType::AppImage) => std::env::var_os("APPIMAGE").is_some(),
        _ => false,
    }
}

async fn latest(handle: &AppHandle) -> Result<Option<Update>, Error> {
    let trouble = |error: tauri_plugin_updater::Error| Error::new("update", error.to_string());
    match handle.updater().map_err(trouble)?.check().await {
        Ok(update) => Ok(update),
        // The release exists, but the file for this system is still being built.
        Err(tauri_plugin_updater::Error::TargetNotFound(_) | tauri_plugin_updater::Error::TargetsNotFound(_)) => {
            Ok(None)
        }
        Err(error) => Err(trouble(error)),
    }
}

pub async fn check(handle: &AppHandle) -> Result<Value, Error> {
    let update = latest(handle).await?;
    Ok(json!(update.map(|update| json!({ "version": update.version, "notes": update.body }))))
}

pub async fn install(handle: &AppHandle, app: &Arc<App>) -> Result<Value, Error> {
    let Some(update) = latest(handle).await? else { return Ok(Value::Null) };
    let (mut done, mut last) = (0_u64, 0_u64);
    let progress = |piece: usize, size: Option<u64>| {
        done += piece as u64;
        let percent = size.map_or(0, |size| done * 100 / size.max(1));
        if percent != last {
            last = percent;
            handle.emit("engine", json!({ "name": "update", "data": percent })).ok();
        }
    };
    let bytes = update.download(progress, || {}).await.map_err(|error| Error::new("update", error.to_string()))?;
    app.shut_down().await;
    update.install(bytes).map_err(|error| Error::new("update", error.to_string()))?;
    handle.restart()
}
