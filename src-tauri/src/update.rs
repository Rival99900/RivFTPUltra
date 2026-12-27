//! The app replaces itself with the last release, without a visit to a web page. Each file is
//! signed, and the key to check it is in `tauri.conf.json`: a file from anywhere else is refused.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rivftp_core::{App, Error};
use serde_json::{Value, json};
use tauri::utils::config::BundleType;
use tauri::utils::platform::bundle_type;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

/// How this copy can be replaced.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// By the plugin: installer, AppImage, macOS app or Debian package.
    Installed,
    /// One program that nobody installed: it takes the place of itself.
    Portable,
    None,
}

fn way() -> Way {
    match bundle_type() {
        Some(BundleType::Nsis | BundleType::App | BundleType::Dmg | BundleType::Deb) => Way::Installed,
        Some(BundleType::AppImage) if std::env::var_os("APPIMAGE").is_some() => Way::Installed,
        None if cfg!(windows) && !cfg!(debug_assertions) => Way::Portable,
        _ => Way::None,
    }
}

pub fn possible() -> bool {
    way() != Way::None
}

fn trouble(error: impl std::fmt::Display) -> Error {
    Error::new("update", error.to_string())
}

async fn latest(handle: &AppHandle) -> Result<Option<Update>, Error> {
    let mut builder = handle.updater_builder();
    if way() == Way::Portable {
        builder = builder.target("windows-x86_64-portable");
    }
    let found = match builder.build().map_err(trouble)?.check().await {
        Ok(update) => update,
        // The release exists, but the file for this system is still being built.
        Err(tauri_plugin_updater::Error::TargetNotFound(_) | tauri_plugin_updater::Error::TargetsNotFound(_)) => None,
        Err(error) => return Err(trouble(error)),
    };
    // Without its own file, a Debian package must not receive the one of the AppImage.
    let is_deb = matches!(bundle_type(), Some(BundleType::Deb));
    Ok(found.filter(|update| !is_deb || update.download_url.path().ends_with(".deb")))
}

pub async fn check(handle: &AppHandle) -> Result<Value, Error> {
    let update = latest(handle).await?;
    Ok(json!(update.map(|update| json!({ "version": update.version, "notes": update.body }))))
}

pub async fn install(handle: &AppHandle, app: &Arc<App>) -> Result<Value, Error> {
    let Some(update) = latest(handle).await? else { return Ok(Value::Null) };
    // Before the download: a folder that refuses files is better known at once.
    let portable = if way() == Way::Portable {
        let program = std::env::current_exe().map_err(trouble)?;
        check_folder(&program)?;
        Some(program)
    } else {
        None
    };
    let (mut done, mut last) = (0_u64, 0_u64);
    let progress = |piece: usize, size: Option<u64>| {
        done += piece as u64;
        let percent = size.map_or(0, |size| done * 100 / size.max(1));
        if percent != last {
            last = percent;
            handle.emit("engine", json!({ "name": "update", "data": percent })).ok();
        }
    };
    // The signature is checked here, before anything is written.
    let bytes = update.download(progress, || {}).await.map_err(trouble)?;
    if let Some(program) = portable {
        let next = replace(&program, &bytes, &handle.package_info().version.to_string(), &update.version)?;
        app.shut_down().await;
        std::process::Command::new(next).spawn().map_err(trouble)?;
        handle.exit(0);
        return Ok(Value::Null);
    }
    app.shut_down().await;
    update.install(bytes).map_err(trouble)?;
    handle.restart()
}

fn beside(program: &Path, end: &str) -> PathBuf {
    let mut name = program.file_name().unwrap_or_default().to_owned();
    name.push(end);
    program.with_file_name(name)
}

fn check_folder(program: &Path) -> Result<(), Error> {
    let trial = beside(program, ".try");
    std::fs::write(&trial, b"").map_err(|error| Error::new("update_folder", format!("{:?}", error.kind())))?;
    std::fs::remove_file(trial).ok();
    Ok(())
}

/// Puts the new program in the place of this one. A running program cannot be deleted on Windows,
/// but it can be renamed: the old one goes away at the next start.
fn replace(program: &Path, bytes: &[u8], from: &str, to: &str) -> Result<PathBuf, Error> {
    let (fresh, old) = (beside(program, ".new"), beside(program, ".old"));
    std::fs::write(&fresh, bytes).map_err(trouble)?;
    std::fs::remove_file(&old).ok();
    // `RivFTPUltra-1.1.0-Windows-Portable.exe` must not hold another version. A name chosen by the
    // person is kept.
    let name = program.file_name().unwrap_or_default().to_string_lossy().replace(from, to);
    let next = program.with_file_name(name);
    std::fs::rename(program, &old).map_err(trouble)?;
    if let Err(error) = std::fs::rename(&fresh, &next) {
        std::fs::rename(&old, program).ok();
        return Err(trouble(error));
    }
    Ok(next)
}

/// Removes the program that the last update replaced.
pub fn tidy() {
    if way() != Way::Portable {
        return;
    }
    let Ok(program) = std::env::current_exe() else { return };
    let Some(items) = program.parent().and_then(|folder| std::fs::read_dir(folder).ok()) else { return };
    for item in items.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if name.starts_with("RivFTPUltra") && name.ends_with(".exe.old") {
            std::fs::remove_file(item.path()).ok();
        }
    }
    std::fs::remove_file(beside(&program, ".old")).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portable_copy_takes_its_own_place() {
        let folder = std::env::temp_dir().join(format!("rivftp-update-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("RivFTPUltra-1.1.0-Windows-Portable.exe");
        std::fs::write(&program, "old").unwrap();
        check_folder(&program).unwrap();
        let next = replace(&program, b"new", "1.1.0", "1.2.0").unwrap();
        assert_eq!(next, folder.join("RivFTPUltra-1.2.0-Windows-Portable.exe"));
        assert_eq!(std::fs::read(&next).unwrap(), b"new");
        assert!(!program.exists());

        // Someone who chose a name keeps it.
        let mine = folder.join("ftp.exe");
        std::fs::write(&mine, "old").unwrap();
        assert_eq!(replace(&mine, b"new", "1.1.0", "1.2.0").unwrap(), mine);
        assert_eq!(std::fs::read(&mine).unwrap(), b"new");
        assert_eq!(std::fs::read(folder.join("ftp.exe.old")).unwrap(), b"old");
        std::fs::remove_dir_all(folder).unwrap();
        assert_eq!(check_folder(Path::new("/nowhere/at/all.exe")).unwrap_err().code, "update_folder");
    }
}
