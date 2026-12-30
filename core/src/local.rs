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
    trash::delete_all(paths).map_err(|error| {
        let words = match &error {
            trash::Error::Os { code, .. } => format!("Other (os error {code})"),
            _ => error.to_string(),
        };
        Error::new("trash", words)
    })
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

/// Copies files and folders into another folder of this computer. A name already taken gets a
/// number, so nothing is ever crushed. Returns the new names.
pub fn copy(paths: &[PathBuf], into: &Path) -> Result<Vec<String>> {
    let mut made = Vec::new();
    for from in paths {
        // A folder copied inside itself would never end.
        if into.canonicalize()?.starts_with(from.canonicalize()?) && from.is_dir() {
            return Err(Error::new("same_place", from.to_string_lossy()));
        }
        let name = from.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let taken = |name: &str| into.join(name).symlink_metadata().is_ok();
        let name = if taken(&name) { free_name(&name, taken) } else { name };
        copy_one(from, &into.join(&name))?;
        made.push(name);
    }
    Ok(made)
}

fn copy_one(from: &Path, to: &Path) -> Result<()> {
    let info = fs::symlink_metadata(from)?;
    if info.is_dir() {
        fs::create_dir(to)?;
        for item in fs::read_dir(from)? {
            let item = item?;
            copy_one(&item.path(), &to.join(item.file_name()))?;
        }
    } else if info.is_file() || from.is_file() {
        fs::copy(from, to)?;
        if let Some(at) = modified(&info) {
            set_modified(to, at).ok();
        }
    }
    Ok(())
}

/// A new empty file, refused when the name is taken.
pub fn create(path: &Path) -> Result<()> {
    Ok(fs::File::options().write(true).create_new(true).open(path).map(|_| ())?)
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

/// Files that the system runs instead of showing. One that comes from a server is never opened
/// that way: it could be a trap.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn runs_when_opened(path: &Path) -> bool {
    const PROGRAMS: &str = " appimage app application appref-ms bat bin chm cmd com command cpl csh desktop exe \
        fish gadget hta inf jar jnlp js jse ksh lnk msc msi msix msp mst pif ps1 ps1xml psc1 psd1 psm1 py pyc pyw \
        reg run scf scpt scr sct settingcontent-ms sh shb terminal tool url vb vbe vbs webloc workflow ws wsc wsf \
        wsh xll zsh ";
    let end = path.extension().map(|end| end.to_string_lossy().to_lowercase());
    end.is_none_or(|end| PROGRAMS.contains(&format!(" {end} ")))
}

/// Opens a file in the usual program of this computer. With `edit`, a file that would run is
/// shown as text instead.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn open(path: &Path, edit: bool) -> Result<()> {
    if edit && runs_when_opened(path) {
        if cfg!(windows) {
            std::process::Command::new("notepad.exe").arg(path).spawn()?;
            return Ok(());
        }
        if cfg!(target_os = "macos") {
            std::process::Command::new("/usr/bin/open").arg("-t").arg(path).spawn()?;
            return Ok(());
        }
        return Err(Error::new("would_run", ""));
    }
    opener::open(path).map_err(open_error)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn open_error(error: opener::OpenError) -> Error {
    match error {
        opener::OpenError::Io(source) | opener::OpenError::Spawn { source, .. } => source.into(),
        _ => Error::new("system", error.to_string()),
    }
}

/// `photo.jpg` becomes `photo (2).jpg`, then `photo (3).jpg`.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    (2..).map(|n| format!("{stem} ({n}){ext}")).find(|name| !taken(name)).expect("numbers do not run out")
}

/// Puts this computer to sleep, or turns it off. The interface has already asked and waited.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn power(sleep: bool) -> Result<()> {
    let line: &[&str] = match (std::env::consts::OS, sleep) {
        ("windows", true) => &["rundll32.exe", "powrprof.dll,SetSuspendState", "0,1,0"],
        ("windows", false) => &["shutdown.exe", "/s", "/t", "0"],
        ("macos", true) => &["pmset", "sleepnow"],
        ("macos", false) => &["osascript", "-e", "tell application \"System Events\" to shut down"],
        (_, true) => &["systemctl", "suspend"],
        (_, false) => &["systemctl", "poweroff"],
    };
    let done = std::process::Command::new(line[0]).args(&line[1..]).status()?;
    if done.success() { Ok(()) } else { Err(Error::new("system", done.to_string())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn programs_from_a_server_are_not_run() {
        for name in ["a.exe", "A.BAT", "x.txt.lnk", "run.sh", "page.hta", "no-extension", "s.ps1", "s.js"] {
            assert!(runs_when_opened(Path::new(name)), "{name}");
        }
        for name in ["a.txt", "index.php", "style.css", "photo.jpg", "page.html", "data.json"] {
            assert!(!runs_when_opened(Path::new(name)), "{name}");
        }
    }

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
    fn copies_never_crush_anything() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::create_dir_all(a.join("deep/er")).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("deep/er/x.txt"), "x").unwrap();
        fs::write(b.join("deep"), "mine").unwrap();
        assert_eq!(copy(&[a.join("deep")], &b).unwrap(), ["deep (2)"]);
        assert_eq!(fs::read_to_string(b.join("deep (2)/er/x.txt")).unwrap(), "x");
        assert_eq!(fs::read_to_string(b.join("deep")).unwrap(), "mine");
        assert_eq!(copy(&[a.join("deep")], &a.join("deep/er")).unwrap_err().code, "same_place");
        create(&a.join("new.txt")).unwrap();
        assert_eq!(create(&a.join("new.txt")).unwrap_err().code, "exists");
    }

    #[test]
    fn a_copy_gets_the_next_number() {
        let taken = ["photo.jpg", "photo (2).jpg"];
        assert_eq!(free_name("photo.jpg", |name| taken.contains(&name)), "photo (3).jpg");
        assert_eq!(free_name(".env", |_| false), ".env (2)");
    }
}
