//! Every action of the interface goes through [`App::call`], by name and with JSON. The app and
//! the development bridge share it, so what is tested in a browser is what runs in the window.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::Mutex as AsyncMutex;

use crate::error::{Error, Result};
use crate::model::{Entry, Kind, Profile};
use crate::remote::{Progress, Trust};
use crate::session::Session;
use crate::store::Store;
use crate::transfers::{Choice, Item, State, Transfers, Way};
use crate::{filezilla, local, reveal, tools};

/// Sends an event to the interface.
pub type Events = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// The largest file the built-in viewer opens.
const VIEW: u64 = 4 << 20;

pub struct App {
    store: Store,
    trust: Trust,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    connecting: AsyncMutex<()>,
    transfers: Arc<Transfers>,
    tasks: Mutex<HashMap<String, Progress>>,
    events: Events,
}

fn field<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|error| Error::new("bad_request", format!("{name}: {error}")))
}

fn text(args: &Value, name: &str) -> Result<String> {
    field(args, name)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await.map_err(|error| Error::new("system", error.to_string()))?
}

#[derive(Deserialize)]
struct Target {
    path: String,
    kind: Kind,
}

impl App {
    /// Needs a running Tokio runtime.
    pub fn new(dir: PathBuf, events: Events) -> Arc<Self> {
        let store = Store::open(dir);
        let trust = Trust(Arc::new(Mutex::new(store.trusted())));
        let transfers = Transfers::new(events.clone());
        transfers.report();
        Arc::new(Self {
            store,
            trust,
            sessions: Mutex::default(),
            connecting: AsyncMutex::default(),
            transfers,
            tasks: Mutex::default(),
            events,
        })
    }

    /// Where the app keeps its files, unless `RIVFTP_DATA` says otherwise.
    pub fn default_dir() -> PathBuf {
        std::env::var_os("RIVFTP_DATA")
            .map_or_else(|| dirs::config_dir().unwrap_or_else(local::home).join("RivFTPUltra"), PathBuf::from)
    }

    fn session(&self, args: &Value) -> Result<Arc<Session>> {
        let id = text(args, "session")?;
        self.sessions.lock().unwrap().get(&id).cloned().ok_or_else(|| Error::new("no_session", id))
    }

    pub async fn call(self: &Arc<Self>, name: &str, args: Value) -> Result<Value> {
        let args = &args;
        match name {
            // ---------------------------------------------------------- the app itself
            "app.start" => Ok(json!({
                "settings": self.store.settings(),
                "profiles": self.store.profiles(),
                "places": local::places(),
                "home": local::home(),
                "windows": cfg!(windows),
                "version": env!("CARGO_PKG_VERSION"),
                "transfers": self.transfers.list(),
                "sessions": self.sessions.lock().unwrap().values().map(|s| s.describe()).collect::<Vec<_>>(),
                "filezilla": filezilla::default_file(),
                "sshKeys": local::ssh_keys(),
            })),
            "settings.save" => self.store.save_settings(&field(args, "settings")?).map(|()| Value::Null),

            // ---------------------------------------------------------- saved servers
            "profile.save" => {
                let profile = self.store.save_profile(field(args, "profile")?)?;
                let password: Option<String> = field(args, "password")?;
                let warning = match password {
                    Some(password) if profile.save_password => self.store.save_password(&profile.id, &password).err(),
                    _ => None,
                };
                if !profile.save_password {
                    self.store.forget_password(&profile.id);
                }
                Ok(json!({ "profile": profile, "warning": warning }))
            }
            "profile.delete" => self.store.delete_profile(&text(args, "id")?).map(|()| Value::Null),
            "profile.importFilezilla" => self.import_filezilla(args),

            // ---------------------------------------------------------- connections
            "session.open" => self.open(args).await,
            "session.close" => {
                let session = self.session(args)?;
                self.transfers.stop_session(&session.id);
                self.sessions.lock().unwrap().remove(&session.id);
                session.close().await;
                Ok(Value::Null)
            }
            "trust.add" => {
                self.trust.set(&text(args, "address")?, &text(args, "fingerprint")?);
                self.store.save_trusted(&self.trust.0.lock().unwrap()).map(|()| Value::Null)
            }

            // ---------------------------------------------------------- the server side
            "remote.list" => {
                let path = text(args, "path")?;
                Ok(json!({ "path": path, "entries": self.session(args)?.list(&path).await? }))
            }
            "remote.stat" => {
                let path = text(args, "path")?;
                let found = self.session(args)?.run(|remote| Box::pin(async move { remote.stat(&path).await })).await?;
                Ok(json!(found))
            }
            "remote.mkdir" => {
                let path = text(args, "path")?;
                self.session(args)?.run(|remote| Box::pin(async move { remote.make_dir(&path).await })).await?;
                Ok(Value::Null)
            }
            "remote.create" => self.create(args).await,
            "remote.rename" => self.rename(args).await,
            "remote.chmod" => {
                let (paths, mode): (Vec<String>, u32) = (field(args, "paths")?, field(args, "mode")?);
                self.session(args)?
                    .run(|remote| {
                        Box::pin(async move {
                            for path in paths {
                                remote.chmod(&path, mode & 0o7777).await?;
                            }
                            Ok(Value::Null)
                        })
                    })
                    .await
            }
            "remote.raw" => {
                let line = text(args, "line")?;
                self.session(args)?.run(|remote| Box::pin(async move { remote.raw(line.trim()).await })).await
            }
            "remote.methods" => {
                let path = text(args, "path")?;
                self.session(args)?
                    .run(|remote| Box::pin(async move { tools::listing_methods(remote, &path).await }))
                    .await
            }
            "remote.rights" => {
                let path = text(args, "path")?;
                self.session(args)?
                    .run(|remote| Box::pin(async move { tools::check_rights(remote, &path).await }))
                    .await
            }

            // ---------------------------------------------------------- long jobs, with progress
            "task.deepLook" | "task.search" | "task.usage" | "task.delete" | "task.compare" => {
                self.task(name, args).await
            }
            "task.cancel" => {
                if let Some(task) = self.tasks.lock().unwrap().get(&text(args, "task")?) {
                    task.cancel.cancel();
                }
                Ok(Value::Null)
            }

            // ---------------------------------------------------------- transfers
            "transfer.start" => {
                let session = self.session(args)?;
                let way: Way = field(args, "way")?;
                let items: Vec<Item> = field(args, "items")?;
                let choice: Option<Choice> = field(args, "choice")?;
                let into = text(args, "into")?;
                Ok(json!(self.transfers.start(session, way, items, into, choice.unwrap_or_default()).await?))
            }
            "transfer.answer" => {
                self.transfers.answer(&field::<Vec<u64>>(args, "ids")?, field(args, "choice")?);
                Ok(Value::Null)
            }
            "transfer.pause" => {
                self.transfers.stop(&field::<Vec<u64>>(args, "ids")?, State::Paused);
                Ok(Value::Null)
            }
            "transfer.cancel" => {
                self.transfers.stop(&field::<Vec<u64>>(args, "ids")?, State::Cancelled);
                Ok(Value::Null)
            }
            "transfer.resume" => {
                self.transfers.resume(&field::<Vec<u64>>(args, "ids")?);
                Ok(Value::Null)
            }
            "transfer.clear" => {
                self.transfers.clear();
                Ok(self.transfers.list())
            }

            // ---------------------------------------------------------- viewing and editing
            "file.read" => self.read(args).await,
            "file.write" => self.write(args).await,

            // ---------------------------------------------------------- this computer
            "local.list" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || local::list(&path)).await
            }
            "local.mkdir" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || Ok(std::fs::create_dir(path)?)).await.map(|()| Value::Null)
            }
            "local.rename" => {
                let (from, to): (PathBuf, PathBuf) = (field(args, "from")?, field(args, "to")?);
                blocking(move || local::rename(&from, &to)).await.map(|()| Value::Null)
            }
            "local.delete" => {
                let paths: Vec<PathBuf> = field(args, "paths")?;
                blocking(move || local::delete(&paths)).await.map(|()| Value::Null)
            }
            "local.open" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || opener::open(path).map_err(|error| Error::new("system", error.to_string())))
                    .await
                    .map(|()| Value::Null)
            }
            _ => Err(Error::new("bad_request", name)),
        }
    }

    async fn open(&self, args: &Value) -> Result<Value> {
        let profile: Profile = field(args, "profile")?;
        if profile.host.trim().is_empty() {
            return Err(Error::new("bad_host", ""));
        }
        let given: Option<String> = field(args, "password")?;
        let password = match given {
            Some(password) => password,
            None => {
                let id = profile.id.clone();
                let saved = if id.is_empty() { None } else { self.store.password(&id) };
                match saved {
                    Some(password) => password,
                    None if profile.save_password && !profile.user.is_empty() && profile.key_file.is_empty() => {
                        return Err(Error::new("need_password", ""));
                    }
                    None => String::new(),
                }
            }
        };
        let allow_plain: Option<bool> = field(args, "allowPlain")?;
        let id = text(args, "session")?;
        let _one_at_a_time = self.connecting.lock().await;
        let session = Session::open(
            id.clone(),
            profile,
            password,
            allow_plain.unwrap_or(false),
            self.trust.clone(),
            self.events.clone(),
        )
        .await?;
        let described = session.describe();
        self.sessions.lock().unwrap().insert(id, session.clone());
        if !session.profile.id.is_empty()
            && let Some(mut saved) = self.store.profiles().into_iter().find(|saved| saved.id == session.profile.id)
        {
            saved.last_used = crate::time::now();
            self.store.save_profile(saved)?;
        }
        Ok(described)
    }

    fn import_filezilla(&self, args: &Value) -> Result<Value> {
        let path: PathBuf = field(args, "path")?;
        let sites = filezilla::read(&std::fs::read_to_string(path)?)?;
        let known = self.store.profiles();
        let (mut added, mut without_password) = (0, 0);
        for (profile, password) in sites {
            let same = |other: &Profile| {
                other.host == profile.host && other.user == profile.user && other.port() == profile.port()
            };
            if known.iter().any(same) {
                continue;
            }
            let saved = self.store.save_profile(profile)?;
            added += 1;
            match password {
                Some(password) => self.store.save_password(&saved.id, &password)?,
                None => without_password += 1,
            }
        }
        Ok(json!({ "added": added, "withoutPassword": without_password, "profiles": self.store.profiles() }))
    }

    /// A new empty file, refused when the name is taken.
    async fn create(&self, args: &Value) -> Result<Value> {
        let path = text(args, "path")?;
        self.session(args)?
            .run(|remote| {
                Box::pin(async move {
                    if remote.stat(&path).await?.is_some() {
                        return Err(Error::new("exists", path));
                    }
                    remote.upload(&path, 0, &mut tokio::io::empty(), &Progress::default()).await?;
                    Ok(Value::Null)
                })
            })
            .await
    }

    /// Several servers replace the destination of a rename without a word, so it is checked first.
    async fn rename(&self, args: &Value) -> Result<Value> {
        let (from, to) = (text(args, "from")?, text(args, "to")?);
        self.session(args)?
            .run(|remote| {
                Box::pin(async move {
                    let same = from.to_lowercase() == to.to_lowercase();
                    if !same && remote.stat(&to).await?.is_some() {
                        return Err(Error::new("exists", to));
                    }
                    remote.rename(&from, &to).await?;
                    Ok(Value::Null)
                })
            })
            .await
    }

    async fn task(&self, name: &str, args: &Value) -> Result<Value> {
        let (session, id, path) = (self.session(args)?, text(args, "task")?, text(args, "path")?);
        let progress = Progress::default();
        self.tasks.lock().unwrap().insert(id.clone(), progress.clone());
        let result = self.run_task(name, args, &session, &id, &path, &progress).await;
        self.tasks.lock().unwrap().remove(&id);
        result
    }

    async fn run_task(
        &self,
        name: &str,
        args: &Value,
        session: &Session,
        id: &str,
        path: &str,
        progress: &Progress,
    ) -> Result<Value> {
        let mut remote = session.borrow().await?;
        // At most ten messages per second, except for the ones that carry results.
        let mut last = Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now);
        let tell = |mut data: Value| {
            let useful = data["hits"].as_array().is_some_and(|hits| !hits.is_empty());
            if useful || last.elapsed() > Duration::from_millis(100) {
                last = Instant::now();
                data["task"] = id.into();
                (self.events)("task", data);
            }
        };
        let result = match name {
            "task.deepLook" => {
                let extra: Option<Vec<String>> = field(args, "names")?;
                let mut tell = tell;
                let step = |at: usize, of: usize| tell(json!({ "at": at, "of": of }));
                reveal::look(&mut remote, path, &extra.unwrap_or_default(), progress, step)
                    .await
                    .map(|found| json!(found))
            }
            "task.search" => tools::search(&mut remote, path, &text(args, "pattern")?, progress, tell).await,
            "task.usage" => tools::usage(&mut remote, path, progress, tell).await,
            "task.delete" => {
                let targets: Vec<Target> = field(args, "targets")?;
                let targets: Vec<_> = targets.into_iter().map(|target| (target.path, target.kind)).collect();
                tools::delete(&mut remote, &targets, progress, tell).await
            }
            _ => {
                let folder: PathBuf = field(args, "local")?;
                let here = blocking(move || tools::local_tree(&folder)).await?;
                let there = tools::remote_tree(&mut remote, path, progress, tell).await;
                there.map(|there| {
                    let (found, same) = tools::differences(&here, &there);
                    json!({ "items": found, "same": same })
                })
            }
        };
        if !matches!(&result, Err(error) if error.is_connection()) {
            session.give_back(remote);
        }
        result
    }

    async fn read(&self, args: &Value) -> Result<Value> {
        let path = text(args, "path")?;
        let side: Option<String> = field(args, "session")?;
        let (bytes, info): (Vec<u8>, Entry) = if side.is_none() {
            let path = PathBuf::from(&path);
            blocking(move || {
                let info = std::fs::metadata(&path)?;
                if info.len() > VIEW {
                    return Err(Error::new("too_large", info.len().to_string()));
                }
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                Ok((std::fs::read(&path)?, local::describe(name, &path, &info)))
            })
            .await?
        } else {
            let session = self.session(args)?;
            let path = path.clone();
            session
                .run(|remote| {
                    Box::pin(async move {
                        let info = remote.stat(&path).await?.ok_or_else(|| Error::new("not_found", path.as_str()))?;
                        if info.size > VIEW {
                            return Err(Error::new("too_large", info.size.to_string()));
                        }
                        let mut bytes = Vec::new();
                        remote.download(&path, 0, &mut bytes, &Progress::default()).await?;
                        Ok((bytes, info))
                    })
                })
                .await?
        };
        let mut out = json!({ "path": path, "entry": info, "size": bytes.len() });
        match decode(&bytes) {
            Some((text, encoding)) => {
                out["encoding"] = encoding.into();
                out["crlf"] = text.contains("\r\n").into();
                out["text"] = text.into();
            }
            None => out["base64"] = base64::engine::general_purpose::STANDARD.encode(&bytes).into(),
        }
        Ok(out)
    }

    async fn write(&self, args: &Value) -> Result<Value> {
        let path = text(args, "path")?;
        let mut content = text(args, "text")?.replace("\r\n", "\n");
        if field::<Option<bool>>(args, "crlf")?.unwrap_or(false) {
            content = content.replace('\n', "\r\n");
        }
        let bytes = encode(&content, &text(args, "encoding")?)?;
        let side: Option<String> = field(args, "session")?;
        if side.is_none() {
            return blocking(move || {
                std::fs::write(&path, &bytes)?;
                let info = std::fs::metadata(&path)?;
                Ok(json!({ "entry": local::describe(path.clone(), Path::new(&path), &info) }))
            })
            .await;
        }
        let expected: Option<Entry> = field(args, "expected")?;
        let force = field::<Option<bool>>(args, "force")?.unwrap_or(false);
        let session = self.session(args)?;
        let target = path.clone();
        let (old, entry) = session
            .run(|remote| {
                Box::pin(async move {
                    let now = remote.stat(&target).await?;
                    if let (Some(now), Some(expected), false) = (&now, &expected, force) {
                        let moved = now.size != expected.size
                            || matches!((now.mtime, expected.mtime), (Some(a), Some(b)) if a != b);
                        if moved {
                            return Err(Error::new("changed_on_server", ""));
                        }
                    }
                    let mut old = Vec::new();
                    if now.is_some() {
                        remote.download(&target, 0, &mut old, &Progress::default()).await?;
                    }
                    remote.upload(&target, 0, &mut &bytes[..], &Progress::default()).await?;
                    Ok((old, remote.stat(&target).await?))
                })
            })
            .await?;
        let backup =
            if old.is_empty() { None } else { Some(self.store.back_up(&session.profile.host, &path, &old)?) };
        Ok(json!({ "entry": entry, "backup": backup }))
    }

    /// Says goodbye to every server when the window closes.
    pub async fn shut_down(&self) {
        let sessions: Vec<_> = self.sessions.lock().unwrap().drain().map(|(_, session)| session).collect();
        for session in sessions {
            let _ = tokio::time::timeout(Duration::from_secs(2), session.close()).await;
        }
    }

    pub fn data_dir(&self) -> &Path {
        self.store.dir()
    }
}

/// Text or not? Zero bytes only exist in binary files, or in UTF-16 which starts with a mark.
fn decode(bytes: &[u8]) -> Option<(String, &'static str)> {
    let wide = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| read(*pair)).collect();
        String::from_utf16(&units).ok()
    };
    if let Some(rest) = bytes.strip_prefix(b"\xff\xfe") {
        return wide(rest, u16::from_le_bytes).map(|text| (text, "utf-16le"));
    }
    if let Some(rest) = bytes.strip_prefix(b"\xfe\xff") {
        return wide(rest, u16::from_be_bytes).map(|text| (text, "utf-16be"));
    }
    if bytes.contains(&0) {
        return None;
    }
    if let Some(rest) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        return std::str::from_utf8(rest).ok().map(|text| (text.to_owned(), "utf-8-bom"));
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Some((text.to_owned(), "utf-8")),
        Err(_) => {
            let odd = bytes.iter().filter(|&&b| b < 32 && !matches!(b, b'\n' | b'\r' | b'\t' | 12 | 27)).count();
            (odd * 50 < bytes.len()).then(|| (bytes.iter().map(|&b| char::from(b)).collect(), "latin-1"))
        }
    }
}

fn encode(text: &str, encoding: &str) -> Result<Vec<u8>> {
    let with = |mark: &[u8], rest: Vec<u8>| [mark, &rest].concat();
    Ok(match encoding {
        "utf-8-bom" => with(b"\xef\xbb\xbf", text.as_bytes().to_vec()),
        "utf-16le" => with(b"\xff\xfe", text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
        "utf-16be" => with(b"\xfe\xff", text.encode_utf16().flat_map(u16::to_be_bytes).collect()),
        "latin-1" => text
            .chars()
            .map(|c| u8::try_from(u32::from(c)).map_err(|_| Error::new("cannot_encode", c.to_string())))
            .collect::<Result<_>>()?,
        _ => text.as_bytes().to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_keeps_its_encoding() {
        for bytes in [
            &b"caf\xe9\n"[..],
            "café\n".as_bytes(),
            b"\xef\xbb\xbfcaf\xc3\xa9",
            b"\xff\xfec\0a\0",
            b"\xfe\xff\0c\0a",
            b"",
        ] {
            let (text, encoding) = decode(bytes).unwrap();
            assert_eq!(encode(&text, encoding).unwrap(), bytes, "{encoding}");
        }
        assert!(decode(b"PK\x03\x04\0\0").is_none());
        assert_eq!(encode("é€", "latin-1").unwrap_err().code, "cannot_encode");
    }
}
