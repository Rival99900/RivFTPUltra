//! The files of this computer.

use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::model::{Entry, Hidden, Kind};

/// The first folder shown on this device. On phones, it is the one that other apps see too.
pub fn home() -> PathBuf {
    if cfg!(target_os = "android") {
        return PathBuf::from("/storage/emulated/0");
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    if cfg!(target_os = "ios") { home.join("Documents") } else { home }
}

/// The starting points shown at the top of the local side.
pub fn places() -> Value {
    let mut out = Vec::new();
    let mut add = |id: &str, path: Option<PathBuf>| {
        if let Some(path) = path.filter(|path| path.is_dir()) {
            out.push(json!({ "id": id, "path": path }));
        }
    };
    if cfg!(any(target_os = "android", target_os = "ios")) {
        add("home", Some(home()));
        add("downloads", Some(home().join("Download")));
        add("pictures", Some(home().join("DCIM")));
        add("documents", Some(home().join("Documents")));
        // Memory cards and USB keys.
        for item in fs::read_dir("/storage").into_iter().flatten().flatten() {
            if !["emulated", "self"].contains(&item.file_name().to_string_lossy().as_ref()) {
                add("drive", Some(item.path()));
            }
        }
        return json!(out);
    }
    add("home", dirs::home_dir());
    add("desktop", dirs::desktop_dir());
    add("documents", dirs::document_dir());
    add("downloads", dirs::download_dir());
    if cfg!(windows) {
        for letter in 'A'..='Z' {
            add("drive", Some(PathBuf::from(format!("{letter}:\\"))));
        }
    } else {
        add("drive", Some(PathBuf::from("/")));
        for base in ["/Volumes", "/media", "/run/media"] {
            for item in fs::read_dir(base).into_iter().flatten().flatten() {
                add("drive", Some(item.path()));
            }
        }
    }
    json!(out)
}

pub fn list(dir: &Path) -> Result<Value> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let Ok(info) = item.metadata() else { continue };
        entries.push(describe(item.file_name().to_string_lossy().into_owned(), &item.path(), &info));
    }
    Ok(json!({ "path": dir, "parent": dir.parent(), "entries": entries }))
}

pub fn describe(name: String, path: &Path, info: &Metadata) -> Entry {
    let kind = if info.is_symlink() {
        Kind::Link
    } else if info.is_dir() {
        Kind::Dir
    } else {
        Kind::File
    };
    let mut entry = Entry::new(name, kind);
    entry.size = if info.is_file() { info.len() } else { 0 };
    entry.mtime = modified(info);
    entry.precise = true;
    if kind == Kind::Link {
        entry.target = fs::read_link(path).ok().map(|target| target.to_string_lossy().into_owned());
    }
    attributes(&mut entry, info);
    entry
}

#[cfg(windows)]
fn attributes(entry: &mut Entry, info: &Metadata) {
    use std::os::windows::fs::MetadataExt;
    if info.file_attributes() & 0x6 != 0 {
        entry.hidden = Some(Hidden::System);
    }
}

#[cfg(not(windows))]
fn attributes(entry: &mut Entry, info: &Metadata) {
    use std::os::unix::fs::PermissionsExt;
    entry.mode = Some(info.permissions().mode() & 0o7777);
    debug_assert_ne!(entry.hidden, Some(Hidden::System));
}

pub fn modified(info: &Metadata) -> Option<i64> {
    info.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|time| time.as_secs() as i64)
}

pub fn set_modified(path: &Path, at: i64) -> Result<()> {
    let time = UNIX_EPOCH + std::time::Duration::from_secs(at.max(0) as u64);
    Ok(fs::File::options().write(true).open(path)?.set_modified(time)?)
}

/// Files go to the recycle bin, never straight to oblivion.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn delete(paths: &[PathBuf]) -> Result<()> {
    trash::delete_all(paths).map_err(|error| Error::new("trash", error.to_string()))
}

/// Phones have no recycle bin: the interface says so before asking.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn delete(paths: &[PathBuf]) -> Result<()> {
    for path in paths {
        if path.is_dir() && !path.is_symlink() { fs::remove_dir_all(path)? } else { fs::remove_file(path)? }
    }
    Ok(())
}

pub fn rename(from: &Path, to: &Path) -> Result<()> {
    if to.exists() && !same_file(from, to) {
        return Err(Error::new("exists", to.to_string_lossy()));
    }
    Ok(fs::rename(from, to)?)
}

/// Changing `Photo.JPG` to `photo.jpg` is fine even where both names mean the same file.
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// The first private keys found in the usual SSH folder.
pub fn ssh_keys() -> Vec<PathBuf> {
    let folder = home().join(".ssh");
    let mut keys: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|item| item.path())
        .filter(|path| path.extension().is_none_or(|ext| ext == "pem" || ext == "ppk"))
        .filter(|path| {
            fs::read(path).is_ok_and(|bytes| {
                bytes.len() < 32_768 && (bytes.starts_with(b"-----BEGIN") || bytes.starts_with(b"PuTTY-User-Key"))
            })
        })
        .collect();
    keys.sort();
    keys
}

/// A name from a server, made safe to write on this computer. A hostile server could send
/// `../../autostart/x`, and Windows refuses several characters and names.
pub fn safe_name(name: &str, windows: bool) -> String {
    let mut out: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            '<' | '>' | ':' | '"' | '|' | '?' | '*' if windows => '_',
            c if windows && c.is_control() => '_',
            c => c,
        })
        .collect();
    if windows {
        out.truncate(out.trim_end_matches(['.', ' ']).len());
        let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
        let numbered = stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit();
        if numbered || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
            out.insert(0, '_');
        }
    }
    if out.is_empty() || out == "." || out == ".." { "_".into() } else { out }
}

/// `photo.jpg` becomes `photo (2).jpg`, then `photo (3).jpg`.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    (2..).map(|n| format!("{stem} ({n}){ext}")).find(|name| !taken(name)).expect("numbers do not run out")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_names_stay_in_their_folder() {
        assert_eq!(safe_name("../../evil", false), ".._.._evil");
        assert_eq!(safe_name("..", false), "_");
        assert_eq!(safe_name("..\\..\\evil.exe", true), ".._.._evil.exe");
        assert_eq!(safe_name("a:b?.txt", true), "a_b_.txt");
        assert_eq!(safe_name("con.txt", true), "_con.txt");
        assert_eq!(safe_name("COM1", true), "_COM1");
        assert_eq!(safe_name("notes. . ", true), "notes");
        assert_eq!(safe_name("a:b?.txt", false), "a:b?.txt");
    }

    #[test]
    fn a_copy_gets_the_next_number() {
        let taken = ["photo.jpg", "photo (2).jpg"];
        assert_eq!(free_name("photo.jpg", |name| taken.contains(&name)), "photo (3).jpg");
        assert_eq!(free_name(".env", |_| false), ".env (2)");
    }
}
