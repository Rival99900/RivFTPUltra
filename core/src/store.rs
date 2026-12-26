//! What the app remembers. Passwords go to the keychain of the system (Credential Manager,
//! Keychain, Secret Service) and never to a file of the app.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use keyring::Entry;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::model::Profile;

const SERVICE: &str = "RivFTPUltra";

pub struct Store {
    dir: PathBuf,
    profiles: Mutex<Vec<Profile>>,
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        fs::create_dir_all(&dir).ok();
        let profiles = load(&dir.join("servers.json")).unwrap_or_default();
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
        Entry::new(SERVICE, id).ok()?.get_password().ok()
    }

    pub fn save_password(&self, id: &str, password: &str) -> Result<()> {
        Entry::new(SERVICE, id)
            .and_then(|entry| entry.set_password(password))
            .map_err(|error| Error::new("keychain", error.to_string()))
    }

    pub fn forget_password(&self, id: &str) {
        if let Ok(entry) = Entry::new(SERVICE, id) {
            entry.delete_credential().ok();
        }
    }

    pub fn trusted(&self) -> HashMap<String, String> {
        load(&self.dir.join("trusted.json")).unwrap_or_default()
    }

    pub fn save_trusted(&self, trusted: &HashMap<String, String>) -> Result<()> {
        write(&self.dir.join("trusted.json"), trusted)
    }

    pub fn settings(&self) -> Value {
        load(&self.dir.join("settings.json")).unwrap_or_else(|| json!({}))
    }

    pub fn save_settings(&self, settings: &Value) -> Result<()> {
        write(&self.dir.join("settings.json"), settings)
    }

    /// Keeps the previous version of a file edited in the app.
    pub fn back_up(&self, host: &str, path: &str, bytes: &[u8]) -> Result<PathBuf> {
        let safe = |text: &str| crate::local::safe_name(text, true);
        let dir = self.dir.join("backups").join(safe(host));
        fs::create_dir_all(&dir)?;
        let stamp = crate::time::format_ftp(crate::time::now());
        let file = dir.join(format!("{stamp} {}", safe(crate::model::base_name(path))));
        fs::write(&file, bytes)?;
        Ok(file)
    }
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
