//! What the app remembers. Passwords go to the keychain of the system (Credential Manager,
//! Keychain, Secret Service) and never to a file of the app.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::model::Profile;

/// Phones keep the folder of each app closed to all the others, so a file there is enough.
/// Android and iOS encrypt it with the code of the phone.
#[cfg(any(target_os = "android", target_os = "ios"))]
mod vault {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    pub static PLACE: OnceLock<PathBuf> = OnceLock::new();
    static TURN: Mutex<()> = Mutex::new(());

    fn all() -> Option<HashMap<String, String>> {
        serde_json::from_slice(&std::fs::read(PLACE.get()?).ok()?).ok()
    }

    fn change(edit: impl FnOnce(&mut HashMap<String, String>)) -> Result<(), String> {
        let _turn = TURN.lock().map_err(|error| error.to_string())?;
        let mut passwords = all().unwrap_or_default();
        edit(&mut passwords);
        let place = PLACE.get().ok_or("no place")?;
        let next = place.with_extension("new");
        std::fs::write(&next, serde_json::to_vec(&passwords).map_err(|error| error.to_string())?)
            .and_then(|()| std::fs::rename(&next, place))
            .map_err(|error| error.to_string())
    }

    pub fn read(id: &str) -> Option<String> {
        all()?.remove(id)
    }

    pub fn write(id: &str, password: &str) -> Result<(), String> {
        change(|passwords| drop(passwords.insert(id.to_owned(), password.to_owned())))
    }

    pub fn erase(id: &str) {
        change(|passwords| drop(passwords.remove(id))).ok();
    }
}

/// The keychain of the system.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod vault {
    use keyring::Entry;

    const SERVICE: &str = "RivFTPUltra";

    pub fn read(id: &str) -> Option<String> {
        Entry::new(SERVICE, id).ok()?.get_password().ok()
    }

    pub fn write(id: &str, password: &str) -> Result<(), String> {
        Entry::new(SERVICE, id).and_then(|entry| entry.set_password(password)).map_err(|error| error.to_string())
    }

    pub fn erase(id: &str) {
        if let Ok(entry) = Entry::new(SERVICE, id) {
            entry.delete_credential().ok();
        }
    }
}

pub struct Store {
    dir: PathBuf,
    profiles: Mutex<Vec<Profile>>,
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        fs::create_dir_all(&dir).ok();
        #[cfg(any(target_os = "android", target_os = "ios"))]
        vault::PLACE.set(dir.join("passwords")).ok();
        // Only this account may look at the servers and at the copies of their files.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).ok();
        }
        // Files left open in another program when the app was cut.
        fs::remove_dir_all(dir.join("open")).ok();
        let mut profiles: Vec<Profile> = load(&dir.join("servers.json")).unwrap_or_default();
        for profile in profiles.iter_mut().filter(|item| item.template == "website" && item.looks_like_console()) {
            profile.template = "console".into();
            profile.parallel = 1;
        }
        Self { dir, profiles: Mutex::new(profiles) }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn profiles(&self) -> Vec<Profile> {
        self.profiles.lock().unwrap().clone()
    }

    pub fn save_profile(&self, mut profile: Profile) -> Result<Profile> {
        let mut profiles = self.profiles.lock().unwrap();
        if profile.id.is_empty() {
            profile.id = new_id();
        }
        match profiles.iter_mut().find(|other| other.id == profile.id) {
            Some(slot) => *slot = profile.clone(),
            None => profiles.push(profile.clone()),
        }
        write(&self.dir.join("servers.json"), &*profiles)?;
        Ok(profile)
    }

    pub fn delete_profile(&self, id: &str) -> Result<()> {
        let mut profiles = self.profiles.lock().unwrap();
        profiles.retain(|profile| profile.id != id);
        write(&self.dir.join("servers.json"), &*profiles)?;
        self.forget_password(id);
        Ok(())
    }

    pub fn password(&self, id: &str) -> Option<String> {
        vault::read(id)
    }

    pub fn save_password(&self, id: &str, password: &str) -> Result<()> {
        vault::write(id, password).map_err(|error| Error::new("keychain", error))
    }

    pub fn forget_password(&self, id: &str) {
        vault::erase(id);
    }

    pub fn trusted(&self) -> HashMap<String, String> {
        load(&self.dir.join("trusted.json")).unwrap_or_default()
    }

    pub fn save_trusted(&self, trusted: &HashMap<String, String>) -> Result<()> {
        write(&self.dir.join("trusted.json"), trusted)
    }

    /// The names of the games met on consoles, by their number.
    pub fn titles(&self) -> BTreeMap<String, String> {
        load(&self.dir.join("titles.json")).unwrap_or_default()
    }

    pub fn save_titles(&self, titles: &BTreeMap<String, String>) -> Result<()> {
        write(&self.dir.join("titles.json"), titles)
    }

    /// What the interface keeps for itself, by a name that is known in advance.
    pub fn memo(&self, name: &str) -> Result<Value> {
        Ok(load(&self.memo_file(name)?).unwrap_or(Value::Null))
    }

    pub fn save_memo(&self, name: &str, value: &Value) -> Result<()> {
        write(&self.memo_file(name)?, value)
    }

    fn memo_file(&self, name: &str) -> Result<PathBuf> {
        match name {
            "notes" | "journal" | "tasks" | "queue" | "left" => Ok(self.dir.join(format!("{name}.json"))),
            _ => Err(Error::new("bad_request", name)),
        }
    }

    pub fn settings(&self) -> Value {
        load(&self.dir.join("settings.json")).unwrap_or_else(|| json!({}))
    }

    pub fn save_settings(&self, settings: &Value) -> Result<()> {
        write(&self.dir.join("settings.json"), settings)
    }

    /// Keeps the previous version of a file edited in the app.
    pub fn back_up(&self, host: &str, path: &str, bytes: &[u8]) -> Result<PathBuf> {
        let dir = self.versions_dir(host, path);
        fs::create_dir_all(&dir)?;
        let name = crate::local::safe_name(crate::model::base_name(path), true);
        let stamp = crate::time::format_ftp(crate::time::now());
        let mut file = dir.join(format!("{stamp} {name}"));
        let mut again = 2;
        while file.exists() {
            file = dir.join(format!("{stamp}-{again} {name}"));
            again += 1;
        }
        fs::write(&file, bytes)?;
        for old in self.versions(host, path).into_iter().skip(VERSIONS) {
            fs::remove_file(old.path).ok();
        }
        Ok(file)
    }

    /// One folder for each file: two servers, or two folders, often have an `index.php` each.
    fn versions_dir(&self, host: &str, path: &str) -> PathBuf {
        self.dir.join("backups").join(crate::local::safe_name(host, true)).join(short_hash(path))
    }

    /// The versions of a file kept on this computer, the most recent first.
    pub fn versions(&self, host: &str, path: &str) -> Vec<Version> {
        let files = fs::read_dir(self.versions_dir(host, path)).into_iter().flatten().flatten();
        let mut out: Vec<Version> = files
            .filter_map(|file| {
                let info = file.metadata().ok()?;
                Some(Version { path: file.path(), at: crate::local::modified(&info)?, size: info.len() })
            })
            .collect();
        out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.path.cmp(&a.path)));
        out
    }
}

/// How many previous versions of a file are kept.
const VERSIONS: usize = 30;

#[derive(Debug, serde::Serialize)]
pub struct Version {
    pub path: PathBuf,
    pub at: i64,
    pub size: u64,
}

/// A short folder name for a long path.
pub fn short_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text).iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
    format!("{nanos:x}{:x}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn load<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(value) => Some(value),
        Err(_) => {
            // A damaged file is set aside instead of being overwritten by an empty one.
            fs::rename(path, path.with_extension("damaged.json")).ok();
            None
        }
    }
}

/// Writes next to the file first: a power cut cannot leave half a file.
fn write<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    let draft = path.with_extension("tmp");
    fs::write(&draft, serde_json::to_vec_pretty(value)?)?;
    Ok(fs::rename(draft, path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_are_kept_without_their_password() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into());
        let saved = store.save_profile(Profile { host: "a.org".into(), ..Default::default() }).unwrap();
        store.save_profile(Profile { name: "A".into(), ..saved.clone() }).unwrap();
        let again = Store::open(dir.path().into());
        assert_eq!(again.profiles().len(), 1);
        assert_eq!(again.profiles()[0].name, "A");
        let text = fs::read_to_string(dir.path().join("servers.json")).unwrap();
        assert!(!text.contains("\"password\""));
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("servers.json"), "{oops").unwrap();
        assert!(Store::open(dir.path().into()).profiles().is_empty());
        assert!(dir.path().join("servers.damaged.json").exists());
    }
}
