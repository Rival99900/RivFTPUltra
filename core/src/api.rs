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
use crate::share::{self, Offer, Place};
use crate::store::Store;
use crate::transfers::{Choice, Ends, Item, Skip, State, Transfers, Way};
use crate::{bundle, console, filezilla, insight, local, nearby, photos, reveal, sfo, sshconfig, tools, trash_bin};

/// Sends an event to the interface.
pub type Events = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// The largest file the built-in viewer opens.
const VIEW: u64 = 4 << 20;
/// The same for a sound or a video, which is only played.
const PLAY: u64 = 80 << 20;

pub struct App {
    store: Store,
    trust: Trust,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    connecting: AsyncMutex<()>,
    transfers: Arc<Transfers>,
    tasks: Mutex<HashMap<String, Progress>>,
    /// The pages open for a phone.
    shares: Mutex<HashMap<String, tokio_util::sync::CancellationToken>>,
    /// Folders sent as they change, and files open in another program.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    watches: Mutex<HashMap<String, crate::watch::Watch>>,
    closing: std::sync::atomic::AtomicBool,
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
        let transfers = Transfers::new(events.clone(), store.dir().join("arriving"));
        transfers.report();
        let app = Arc::new(Self {
            store,
            trust,
            sessions: Mutex::default(),
            connecting: AsyncMutex::default(),
            transfers,
            tasks: Mutex::default(),
            shares: Mutex::default(),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            watches: Mutex::default(),
            closing: Default::default(),
            events,
        });
        app.apply(&app.store.settings());
        app.remember_the_queue();
        app
    }

    /// Writes down the transfers that are not finished. At the next start, the interface finds
    /// them in the memo `left`, and offers to continue.
    fn remember_the_queue(self: &Arc<Self>) {
        let before = self.store.memo("queue").unwrap_or_default();
        if let Some(before) = before.as_array().filter(|list| !list.is_empty()) {
            let mut left = self.store.memo("left").ok().and_then(|left| left.as_array().cloned()).unwrap_or_default();
            left.retain(|item| !before.iter().any(|other| other["local"] == item["local"]));
            left.extend(before.iter().cloned());
            if self.store.save_memo("left", &json!(left)).is_ok() {
                self.store.save_memo("queue", &json!([])).ok();
            }
        }
        let app = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut last = Vec::new();
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let Some(app) = app.upgrade() else { return };
                if app.closing.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                let left = app.transfers.left();
                if left != last {
                    app.store.save_memo("queue", &json!(left)).ok();
                    last = left;
                }
            }
        });
    }

    /// Where the app keeps its files, unless `RIVFTP_DATA` says otherwise.
    pub fn default_dir() -> PathBuf {
        std::env::var_os("RIVFTP_DATA")
            .map_or_else(|| dirs::config_dir().unwrap_or_else(local::home).join("RivFTPUltra"), PathBuf::from)
    }

    /// The settings that change how the engine works.
    fn apply(&self, settings: &Value) {
        use std::sync::atomic::Ordering::Relaxed;
        // The interface counts in megabytes per second.
        let limit = settings["speedLimit"].as_f64().unwrap_or(0.0).max(0.0);
        self.transfers.throttle.limit.store((limit * 1_048_576.0) as u64, Relaxed);
        self.transfers.verify.store(settings["verify"].as_bool().unwrap_or(false), Relaxed);
        let patterns = settings["skipNames"].as_str().unwrap_or("").split([',', ';', '\n']).map(str::trim);
        *self.transfers.skip.lock().unwrap() = Skip {
            junk: settings["skipJunk"].as_bool().unwrap_or(false),
            patterns: patterns.filter(|pattern| !pattern.is_empty()).map(str::to_owned).collect(),
        };
    }

    /// In the order they were opened, which is the order of the pages.
    fn open_sessions(&self) -> Vec<Value> {
        let mut list: Vec<_> = self.sessions.lock().unwrap().values().cloned().collect();
        list.sort_by_key(|session| session.since);
        list.iter().map(|session| session.describe()).collect()
    }

    fn session(&self, args: &Value) -> Result<Arc<Session>> {
        self.session_by_id(text(args, "session")?)
    }

    fn session_by_id(&self, id: String) -> Result<Arc<Session>> {
        self.sessions.lock().unwrap().get(&id).cloned().ok_or_else(|| Error::new("no_session", id))
    }

    /// Refuses what would change a server that is only there to be read.
    fn check_lock(&self, name: &str, args: &Value) -> Result<()> {
        let id = match name {
            "remote.mkdir" | "remote.create" | "remote.rename" | "remote.copy" | "remote.raw" | "remote.rights"
            | "trash.put" | "trash.restore" | "task.delete" | "task.rights" | "task.unpack" | "task.speed"
            | "clip.save" | "file.write" | "file.editOutside" | "watch.start" => &args["session"],
            "transfer.start" if args["way"] != "download" => &args["session"],
            "share.start" => &args["into"]["session"],
            _ => return Ok(()),
        };
        // Without a session, the action is about this computer.
        let Some(id) = id.as_str() else { return Ok(()) };
        let session = self.session_by_id(id.to_owned())?;
        if session.read_only.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::new("read_only", ""));
        }
        Ok(())
    }

    pub async fn call(self: &Arc<Self>, name: &str, args: Value) -> Result<Value> {
        let args = &args;
        self.check_lock(name, args)?;
        match name {
            // ---------------------------------------------------------- the app itself
            "app.start" => Ok(json!({
                "settings": self.store.settings(),
                "profiles": self.store.profiles(),
                "places": local::places(),
                "titles": self.store.titles(),
                "home": local::home(),
                "windows": cfg!(windows),
                "version": env!("CARGO_PKG_VERSION"),
                "transfers": self.transfers.list(),
                "sessions": self.open_sessions(),
                "filezilla": self.new_in_filezilla(),
                "sshConfig": self.new_in_ssh(),
                "sshKeys": local::ssh_keys(),
                "mobile": cfg!(any(target_os = "android", target_os = "ios")),
                "platform": std::env::consts::OS,
            })),
            "settings.save" => {
                let settings: Value = field(args, "settings")?;
                self.apply(&settings);
                self.store.save_settings(&settings).map(|()| Value::Null)
            }

            "memo.load" => self.store.memo(&text(args, "name")?),
            "memo.save" => {
                let value: Value = field(args, "value")?;
                self.store.save_memo(&text(args, "name")?, &value).map(|()| Value::Null)
            }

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
            "profile.importSsh" => self.import_ssh(args),

            // ---------------------------------------------------------- connections
            "session.open" => self.open(args).await,
            // Another page on the same server, with a connection of its own.
            "session.twin" => {
                let like = self.session(args)?;
                let id = text(args, "as")?;
                let _one_at_a_time = self.connecting.lock().await;
                let twin = like.twin(id.clone(), self.events.clone()).await?;
                let described = twin.describe();
                self.sessions.lock().unwrap().insert(id, twin);
                Ok(described)
            }
            "session.close" => {
                let session = self.session(args)?;
                self.transfers.stop_session(&session.id);
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                self.watches.lock().unwrap().retain(|id, _| !id.starts_with(&session.id));
                self.sessions.lock().unwrap().remove(&session.id);
                session.close().await;
                Ok(Value::Null)
            }
            "session.readOnly" => {
                let on: bool = field(args, "on")?;
                self.session(args)?.read_only.store(on, std::sync::atomic::Ordering::Relaxed);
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
            "remote.raw" => {
                let (line, dir): (String, Option<String>) = (text(args, "line")?, field(args, "path")?);
                let dir = dir.unwrap_or_else(|| "/".into());
                self.session(args)?.run(|remote| Box::pin(async move { remote.raw(&dir, line.trim()).await })).await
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

            "remote.copy" => {
                let (from, to) = (text(args, "from")?, text(args, "to")?);
                self.copy(&*self.session(args)?, from, to).await
            }
            "remote.space" => {
                let path = text(args, "path")?;
                let space =
                    self.session(args)?.run(|remote| Box::pin(async move { remote.space(&path).await })).await?;
                Ok(json!(space.map(|(free, total)| json!({ "free": free, "total": total }))))
            }
            "trash.put" => {
                let (session, paths): (_, Vec<String>) = (self.session(args)?, field(args, "paths")?);
                let bin = bin_of(&session, paths.first().map_or("", String::as_str));
                let bin = bin.ok_or_else(|| Error::new("no_trash", ""))?;
                let moved = session.run(|r| Box::pin(async move { trash_bin::put(r, &bin, &paths).await })).await?;
                Ok(json!(moved))
            }
            "trash.restore" => {
                let items: Vec<trash_bin::Moved> = field(args, "items")?;
                self.session(args)?
                    .run(|remote| Box::pin(async move { trash_bin::restore(remote, &items).await }))
                    .await?;
                Ok(Value::Null)
            }
            "trash.folder" => {
                let (session, near): (_, Option<String>) = (self.session(args)?, field(args, "path")?);
                // Any name will do: the bin is the one of the disk that holds this folder.
                let near = crate::model::join(near.as_deref().unwrap_or("/"), "x");
                Ok(json!(bin_of(&session, &near).unwrap_or_else(|| "/data/.rivftp-trash".into())))
            }

            // ---------------------------------------------------------- consoles
            "console.labels" => {
                let (dir, names): (String, Vec<String>) = (text(args, "path")?, field(args, "names")?);
                self.labels(&*self.session(args)?, &dir, names).await
            }
            "console.icon" => {
                let session = self.session(args)?;
                let id = text(args, "id")?;
                let id = console::title_id(&id).ok_or_else(|| Error::new("bad_request", id.as_str()))?.to_owned();
                self.icon(&session, &id).await
            }

            // ---------------------------------------------------------- long jobs, with progress
            "task.nearby" => {
                let id = text(args, "task")?;
                let progress = Progress::default();
                self.tasks.lock().unwrap().insert(id.clone(), progress.clone());
                let found = nearby::find(&progress, self.teller(&id)).await;
                self.tasks.lock().unwrap().remove(&id);
                Ok(json!(found?))
            }
            "task.deepLook" | "task.search" | "task.usage" | "task.delete" | "task.compare" | "task.measure"
            | "task.fingerprint" | "task.spots" | "task.rights" | "task.photo" | "task.changes" | "task.recent"
            | "task.health" | "task.twins" | "task.follow" | "task.speed" | "task.pack" | "task.unpack" => {
                Box::pin(self.task(name, args)).await
            }
            "photo.list" => Ok(json!(self.album(&*self.session(args)?).list())),
            "photo.delete" => self.album(&*self.session(args)?).delete(&text(args, "id")?).map(|()| Value::Null),
            "local.unpack" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || bundle::unpack_here(&path)).await
            }

            // ---------------------------------------------------------- with a phone
            "share.start" => Box::pin(self.share(args)).await,
            "share.stop" => {
                if let Some(stop) = self.shares.lock().unwrap().remove(&text(args, "id")?) {
                    stop.cancel();
                }
                Ok(Value::Null)
            }
            "local.measure" => {
                let paths: Vec<PathBuf> = field(args, "paths")?;
                blocking(move || Ok(tools::measure_here(&paths))).await
            }
            "local.fingerprint" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || tools::fingerprint_here(&path)).await.map(Value::from)
            }
            "task.cancel" => {
                if let Some(task) = self.tasks.lock().unwrap().get(&text(args, "task")?) {
                    task.cancel.cancel();
                }
                Ok(Value::Null)
            }

            // ---------------------------------------------------------- transfers
            "transfer.start" => {
                let source: Option<String> = field(args, "source")?;
                let source = source.map(|id| self.session_by_id(id)).transpose()?;
                let ends = Ends { session: self.session(args)?, source };
                let way: Way = field(args, "way")?;
                let items: Vec<Item> = field(args, "items")?;
                let choice: Option<Choice> = field(args, "choice")?;
                let into = text(args, "into")?;
                Ok(json!(self.transfers.start(ends, way, items, into, choice.unwrap_or_default()).await?))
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
            "transfer.first" => {
                self.transfers.push_forward(&field::<Vec<u64>>(args, "ids")?);
                Ok(Value::Null)
            }
            "transfer.clear" => {
                self.transfers.clear();
                Ok(self.transfers.list())
            }

            // ---------------------------------------------------------- viewing and editing
            "file.read" => self.read(args).await,
            "file.write" => self.write(args).await,
            "file.versions" => {
                let host = self.session(args)?.profile.host.clone();
                Ok(json!(self.store.versions(&host, &text(args, "path")?)))
            }
            "file.picture" => self.picture(args).await,
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            "file.editOutside" => self.edit_outside(args).await,
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            "watch.start" => self.keep_sending(args),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            "watch.stop" => {
                self.watches.lock().unwrap().remove(&text(args, "id")?);
                Ok(Value::Null)
            }

            // What was copied in another program, saved as a file.
            "clip.save" => self.save_clip(args).await,

            // ---------------------------------------------------------- this computer
            "local.list" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || local::list(&path)).await
            }
            "local.space" => {
                let path: PathBuf = field(args, "path")?;
                let space = blocking(move || Ok((fs4::available_space(&path)?, fs4::total_space(&path)?))).await?;
                Ok(json!({ "free": space.0, "total": space.1 }))
            }
            "local.mkdir" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || Ok(std::fs::create_dir(path)?)).await.map(|()| Value::Null)
            }
            "local.create" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || local::create(&path)).await.map(|()| Value::Null)
            }
            "local.copy" => {
                let (paths, into): (Vec<PathBuf>, PathBuf) = (field(args, "paths")?, field(args, "into")?);
                blocking(move || local::copy(&paths, &into)).await.map(|names| json!(names))
            }
            "local.rename" => {
                let (from, to): (PathBuf, PathBuf) = (field(args, "from")?, field(args, "to")?);
                blocking(move || local::rename(&from, &to)).await.map(|()| Value::Null)
            }
            "local.delete" => {
                let paths: Vec<PathBuf> = field(args, "paths")?;
                blocking(move || local::delete(&paths)).await.map(|()| Value::Null)
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            "link.open" => {
                let url = text(args, "url")?;
                if !url.starts_with("https://") && !url.starts_with("http://") {
                    return Err(Error::new("bad_request", url));
                }
                // The tests have no browser to open.
                if std::env::var_os("RIVFTP_NO_OPEN").is_none() {
                    blocking(move || opener::open_browser(url).map_err(local::open_error)).await?;
                }
                Ok(Value::Null)
            }
            // Once the last transfer is over.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            "system.power" => {
                let sleep = text(args, "what")? == "sleep";
                // The tests must not turn their computer off.
                if std::env::var_os("RIVFTP_NO_OPEN").is_none() {
                    self.store.save_memo("queue", &json!(self.transfers.left())).ok();
                    blocking(move || local::power(sleep)).await?;
                }
                Ok(Value::Null)
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            "local.open" => {
                let path: PathBuf = field(args, "path")?;
                blocking(move || local::open(&path, false)).await.map(|()| Value::Null)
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
        let jump = if profile.jump.is_empty() {
            None
        } else {
            let gate = self.store.profiles().into_iter().find(|saved| saved.id == profile.jump);
            let gate = gate.ok_or_else(|| Error::new("jump_missing", ""))?;
            let secret = self.store.password(&gate.id).unwrap_or_default();
            if secret.is_empty() && gate.key_file.is_empty() {
                return Err(Error::new("jump_password", gate.name));
            }
            Some((gate, secret))
        };
        let id = text(args, "session")?;
        let address = profile.address();
        let _one_at_a_time = self.connecting.lock().await;
        let session = Session::open(
            id.clone(),
            profile,
            password,
            allow_plain.unwrap_or(false),
            jump,
            self.trust.clone(),
            self.events.clone(),
        )
        .await
        .map_err(|mut error| {
            // An identity to confirm says whose it is. It can be the server in front of this one.
            if let Some(detail) = error.detail.as_object_mut() {
                detail.entry("address").or_insert_with(|| address.into());
            }
            error
        })?;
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

    /// The file of FileZilla, when it holds a server that is not here yet.
    fn new_in_filezilla(&self) -> Option<PathBuf> {
        let known = self.store.profiles();
        filezilla::default_file().filter(|file| {
            let sites = std::fs::read_to_string(file).ok().and_then(|text| filezilla::read(&text).ok());
            sites.is_some_and(|sites| sites.iter().any(|(site, _)| !known.iter().any(|item| item.same_place(site))))
        })
    }

    fn new_in_ssh(&self) -> Option<PathBuf> {
        let known = self.store.profiles();
        sshconfig::default_file().filter(|file| {
            let hosts = std::fs::read_to_string(file).map(|text| sshconfig::read(&text, &local::home()));
            hosts.is_ok_and(|hosts| hosts.iter().any(|(host, _)| !known.iter().any(|item| item.same_place(host))))
        })
    }

    fn import_filezilla(&self, args: &Value) -> Result<Value> {
        let path: PathBuf = field(args, "path")?;
        let sites = filezilla::read(&std::fs::read_to_string(path)?)?;
        let known = self.store.profiles();
        let (mut added, mut without_password) = (0, 0);
        for (profile, password) in sites {
            if known.iter().any(|other| other.same_place(&profile)) {
                continue;
            }
            let saved = self.store.save_profile(profile)?;
            added += 1;
            // A keychain that does not answer must not stop the import in the middle.
            if password.is_none_or(|password| self.store.save_password(&saved.id, &password).is_err()) {
                without_password += 1;
            }
        }
        Ok(json!({ "added": added, "withoutPassword": without_password, "profiles": self.store.profiles() }))
    }

    fn import_ssh(&self, args: &Value) -> Result<Value> {
        let path: PathBuf = field(args, "path")?;
        let hosts = sshconfig::read(&std::fs::read_to_string(path)?, &local::home());
        let known = self.store.profiles();
        let mut ids: HashMap<String, String> = HashMap::new();
        let mut added = Vec::new();
        for (profile, jump) in hosts {
            match known.iter().find(|other| other.same_place(&profile)) {
                Some(other) => drop(ids.insert(profile.name.clone(), other.id.clone())),
                None => {
                    let saved = self.store.save_profile(profile)?;
                    ids.insert(saved.name.clone(), saved.id.clone());
                    added.push((saved, jump));
                }
            }
        }
        let count = added.len();
        // The servers in between can come later in the file, so they are tied at the end.
        for (mut profile, jump) in added {
            if let Some(id) = jump.and_then(|jump| ids.get(&jump)) {
                profile.jump = id.clone();
                self.store.save_profile(profile)?;
            }
        }
        Ok(json!({ "added": count, "withoutPassword": 0, "profiles": self.store.profiles() }))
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

    /// Sends the news of a task: ten times per second at most, except for the ones that carry results.
    fn teller(&self, id: &str) -> impl FnMut(Value) {
        let (events, id) = (self.events.clone(), id.to_owned());
        let mut last: Option<Instant> = None;
        move |mut data: Value| {
            let useful = data["hits"].as_array().is_some_and(|hits| !hits.is_empty());
            if useful || last.is_none_or(|last| last.elapsed() > Duration::from_millis(100)) {
                last = Some(Instant::now());
                data["task"] = id.as_str().into();
                events("task", data);
            }
        }
    }

    /// The jobs are boxed: together they would fill the memory that a thread gives to its functions.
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
        let tell = self.teller(id);
        let result = match name {
            "task.deepLook" => {
                let extra: Option<Vec<String>> = field(args, "names")?;
                let mut tell = tell;
                let step = |at: usize, of: usize| tell(json!({ "at": at, "of": of }));
                let on_console = session.profile.looks_like_console();
                Box::pin(reveal::look(&mut remote, path, &extra.unwrap_or_default(), on_console, progress, step))
                    .await
                    .map(|found| json!(found))
            }
            "task.search" => {
                let query: tools::Query = serde_json::from_value(args.clone())?;
                Box::pin(tools::search(&mut remote, path, &query, progress, tell)).await
            }
            "task.spots" => Box::pin(console::spots(&mut remote)).await.map(|spots| json!(spots)),
            "task.fingerprint" => {
                Box::pin(tools::fingerprint(&mut remote, path, progress, tell)).await.map(Value::from)
            }
            "task.rights" => {
                let targets: Vec<Target> = field(args, "targets")?;
                let targets: Vec<_> = targets.into_iter().map(|target| (target.path, target.kind)).collect();
                let (mode, reach) = (field(args, "mode")?, field(args, "reach")?);
                Box::pin(tools::set_rights(&mut remote, &targets, mode, reach, progress, tell)).await
            }
            "task.measure" => {
                let targets: Vec<Target> = field(args, "targets")?;
                let targets: Vec<_> = targets.into_iter().map(|target| (target.path, target.kind)).collect();
                Box::pin(tools::measure(&mut remote, &targets, progress, tell)).await
            }
            "task.photo" => {
                Box::pin(self.album(session).take(&mut remote, path, progress, tell)).await.map(|about| json!(about))
            }
            "task.changes" => {
                Box::pin(self.album(session).compare(&mut remote, &text(args, "id")?, progress, tell)).await
            }
            "task.recent" => Box::pin(insight::recent(&mut remote, path, field(args, "since")?, progress, tell)).await,
            "task.health" => {
                let console = session.profile.looks_like_console();
                Box::pin(insight::health(&mut remote, path, console, progress, tell)).await
            }
            "task.twins" => Box::pin(insight::twins(&mut remote, path, progress, tell)).await,
            "task.follow" => {
                Box::pin(insight::follow(&mut remote, path, Duration::from_millis(1500), progress, tell)).await
            }
            "task.speed" => Box::pin(tools::speed(&mut remote, path, progress, tell)).await,
            "task.pack" => {
                let targets: Vec<Target> = field(args, "targets")?;
                let targets: Vec<_> = targets.into_iter().map(|target| (target.path, target.kind)).collect();
                let into: PathBuf = field(args, "into")?;
                Box::pin(bundle::pack(&mut remote, &targets, &into, &text(args, "name")?, progress, tell)).await
            }
            "task.unpack" => Box::pin(bundle::unpack(&mut remote, path, progress, tell)).await,
            "task.usage" => Box::pin(tools::usage(&mut remote, path, progress, tell)).await,
            "task.delete" => {
                let targets: Vec<Target> = field(args, "targets")?;
                let targets: Vec<_> = targets.into_iter().map(|target| (target.path, target.kind)).collect();
                Box::pin(tools::delete(&mut remote, &targets, progress, tell)).await
            }
            _ => {
                let folder: PathBuf = field(args, "local")?;
                let here = blocking(move || tools::local_tree(&folder)).await?;
                let there = Box::pin(tools::remote_tree(&mut remote, path, progress, tell)).await;
                there.map(|there| {
                    let (mut found, same) = tools::differences(&here, &there);
                    // What never travels is not a difference.
                    let skip = self.transfers.skip.lock().unwrap().clone();
                    found.retain(|item| item.path.split('/').all(|part| skip.wants(part)));
                    json!({ "items": found, "same": same })
                })
            }
        };
        if !matches!(&result, Err(error) if error.is_connection()) {
            session.give_back(remote);
        }
        result
    }

    /// The photos of the folders of this server, for this account.
    fn album(&self, session: &Session) -> photos::Album {
        let profile = &session.profile;
        photos::Album::new(self.store.dir(), &format!("{}@{}", profile.user, profile.address()))
    }

    /// Opens a page for a phone of the same network.
    async fn share(&self, args: &Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct Shared {
            session: Option<String>,
            path: String,
            #[serde(default)]
            size: u64,
        }
        let place = |item: &Shared| match &item.session {
            Some(id) => Ok(Place::There(self.session_by_id(id.clone())?, item.path.clone())),
            None => Ok::<_, Error>(Place::Here(PathBuf::from(&item.path))),
        };
        let (items, into): (Vec<Shared>, Option<Shared>) = (field(args, "items")?, field(args, "into")?);
        let mut files = Vec::new();
        for item in &items {
            let name = match &item.session {
                Some(_) => crate::model::base_name(&item.path).to_owned(),
                None => Path::new(&item.path).file_name().unwrap_or_default().to_string_lossy().into_owned(),
            };
            // The size is read again: the page announces it, and it must be exact.
            let size = match place(item)? {
                Place::Here(path) => std::fs::metadata(path)?.len(),
                Place::There(session, path) => {
                    let found = session.run(|remote| Box::pin(async move { remote.stat(&path).await })).await?;
                    found.map_or(item.size, |entry| entry.size)
                }
            };
            files.push((name, size, place(item)?));
        }
        let offer = Offer { files, into: into.as_ref().map(place).transpose()?, words: field(args, "words")? };
        let id = text(args, "id")?;
        let stop = tokio_util::sync::CancellationToken::new();
        let (events, name) = (self.events.clone(), id.clone());
        let tell = move |mut news: Value| {
            news["id"] = name.as_str().into();
            events("share", news);
        };
        // The tests have no home network.
        let ip = match std::env::var("RIVFTP_SHARE_IP") {
            Ok(ip) => ip.parse().map_err(|_| Error::new("no_network", ip))?,
            Err(_) => share::my_address()?,
        };
        let page = share::open(offer, ip, stop.clone(), tell).await?;
        self.shares.lock().unwrap().insert(id, stop);
        Ok(page)
    }

    async fn save_clip(&self, args: &Value) -> Result<Value> {
        let (path, data): (String, String) = (text(args, "path")?, field(args, "base64")?);
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|error| Error::new("bad_request", error.to_string()))?;
        let side: Option<String> = field(args, "session")?;
        if side.is_none() {
            return blocking(move || {
                use std::io::Write;
                std::fs::File::create_new(path)?.write_all(&bytes)?;
                Ok(Value::Null)
            })
            .await;
        }
        self.session(args)?
            .run(|remote| {
                Box::pin(async move {
                    if remote.stat(&path).await?.is_some() {
                        return Err(Error::new("exists", path));
                    }
                    remote.upload(&path, 0, &mut &bytes[..], &Progress::default()).await?;
                    Ok(Value::Null)
                })
            })
            .await
    }

    async fn read(&self, args: &Value) -> Result<Value> {
        let path = text(args, "path")?;
        let side: Option<String> = field(args, "session")?;
        let play = field::<Option<bool>>(args, "play")?.unwrap_or(false);
        let most = if play { PLAY } else { VIEW };
        let (bytes, info): (Vec<u8>, Entry) = if side.is_none() {
            let path = PathBuf::from(&path);
            blocking(move || {
                let info = std::fs::metadata(&path)?;
                if info.len() > most {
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
                        if info.size > most {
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
        if let Some(fields) = sfo::read(&bytes) {
            out["fields"] = json!(fields);
        }
        match decode(&bytes).filter(|_| !play) {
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
        let expected = if field::<Option<bool>>(args, "force")?.unwrap_or(false) { None } else { expected };
        let session = self.session(args)?;
        let (entry, backup) = self.replace(&session, &path, bytes, expected).await?;
        Ok(json!({ "entry": entry, "backup": backup }))
    }

    /// Puts a new version of a file on the server and keeps the old one here. Refuses when the
    /// file is no longer the one that was `expected`.
    async fn replace(
        &self,
        session: &Session,
        path: &str,
        bytes: Vec<u8>,
        expected: Option<Entry>,
    ) -> Result<(Option<Entry>, Option<PathBuf>)> {
        if session.read_only.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::new("read_only", ""));
        }
        let target = path.to_owned();
        let (old, entry) = session
            .run(|remote| {
                Box::pin(async move {
                    let now = remote.stat(&target).await?;
                    if let (Some(now), Some(expected)) = (&now, &expected) {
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
        let backup = if old.is_empty() { None } else { Some(self.store.back_up(&session.profile.host, path, &old)?) };
        Ok((entry, backup))
    }

    /// A second copy on the same server. When the server cannot do it, the file makes the trip
    /// through this computer.
    async fn copy(&self, session: &Session, from: String, to: String) -> Result<Value> {
        let place = self.store.dir().join("open").join(crate::store::short_hash(&format!("{from}:{to}")));
        let draft = place.clone();
        let result = session
            .run(|remote| {
                Box::pin(async move {
                    if remote.stat(&to).await?.is_some() {
                        return Err(Error::new("exists", to));
                    }
                    if remote.info().can_copy {
                        return remote.copy(&from, &to).await;
                    }
                    tokio::fs::create_dir_all(draft.parent().unwrap_or(&draft)).await?;
                    let progress = Progress::default();
                    remote.download(&from, 0, &mut tokio::fs::File::create(&draft).await?, &progress).await?;
                    remote.upload(&to, 0, &mut tokio::fs::File::open(&draft).await?, &progress).await
                })
            })
            .await;
        std::fs::remove_file(place).ok();
        result.map(|()| Value::Null)
    }

    /// The names of games and accounts. A game keeps its name, so it is only asked once in a life.
    async fn labels(&self, session: &Session, dir: &str, names: Vec<String>) -> Result<Value> {
        let mut known = self.store.titles();
        let key = |name: &str| console::title_id(name).map(str::to_owned);
        let missing: Vec<String> =
            names.iter().filter(|name| key(name).is_none_or(|id| !known.contains_key(&id))).cloned().collect();
        let mut out = std::collections::BTreeMap::new();
        if !missing.is_empty() {
            let mut remote = session.borrow().await?;
            out = console::labels(&mut remote, dir, &missing).await?;
            session.give_back(remote);
            let games = out.iter().filter(|(id, _)| key(id).is_some());
            let before = known.len();
            known.extend(games.map(|(id, name)| (id.clone(), name.clone())));
            if known.len() > before {
                self.store.save_titles(&known)?;
            }
        }
        out.extend(
            names.iter().filter_map(|name| key(name)).filter_map(|id| Some((id.clone(), known.get(&id)?.clone()))),
        );
        Ok(json!(out))
    }

    async fn icon(&self, session: &Session, id: &str) -> Result<Value> {
        let _turn = session.pictures.acquire().await.map_err(|_| Error::cancelled())?;
        let mut remote = session.borrow().await?;
        let mut found = None;
        for path in console::icons(id) {
            let mut bytes = Vec::new();
            match remote.download(&path, 0, &mut bytes, &Progress::default()).await {
                Ok(()) if !bytes.is_empty() => {
                    found = Some(bytes);
                    break;
                }
                Err(error) if error.is_connection() => return Err(error),
                _ => {}
            }
        }
        session.give_back(remote);
        Ok(found.map_or(Value::Null, |bytes| json!(base64::engine::general_purpose::STANDARD.encode(bytes))))
    }

    /// A picture for the gallery. It uses a connection of its own, so the folders stay quick.
    async fn picture(&self, args: &Value) -> Result<Value> {
        let path = text(args, "path")?;
        let side: Option<String> = field(args, "session")?;
        let mut bytes = Vec::new();
        if side.is_none() {
            bytes = blocking(move || Ok(std::fs::read(path)?)).await?;
        } else {
            let session = self.session(args)?;
            // Two at a time are enough, and leave room for the transfers.
            let _turn = session.pictures.acquire().await.map_err(|_| Error::cancelled())?;
            let mut remote = session.borrow().await?;
            remote.download(&path, 0, &mut bytes, &Progress::default()).await?;
            session.give_back(remote);
        }
        Ok(json!(base64::engine::general_purpose::STANDARD.encode(bytes)))
    }

    /// Opens a file of the server in the usual program of this computer, and sends it back each
    /// time it is saved there.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    async fn edit_outside(self: &Arc<Self>, args: &Value) -> Result<Value> {
        let (session, path) = (self.session(args)?, text(args, "path")?);
        let source = path.clone();
        let (bytes, entry) = session
            .run(|remote| {
                Box::pin(async move {
                    let entry = remote.stat(&source).await?.ok_or_else(|| Error::new("not_found", source.as_str()))?;
                    let mut bytes = Vec::new();
                    remote.download(&source, 0, &mut bytes, &Progress::default()).await?;
                    Ok((bytes, entry))
                })
            })
            .await?;
        let id = format!("{}:{path}", session.id);
        let folder = self.store.dir().join("open").join(crate::store::short_hash(&id));
        std::fs::create_dir_all(&folder)?;
        let file = folder.join(local::safe_name(crate::model::base_name(&path), cfg!(windows)));
        std::fs::write(&file, bytes)?;

        let app = Arc::downgrade(self);
        let known = Arc::new(AsyncMutex::new((Some(entry), std::fs::read(&file)?)));
        let (runtime, target, copy) = (tokio::runtime::Handle::current(), path, file.clone());
        let watch = crate::watch::start(&file, move |_| {
            let (Some(app), known, session) = (app.upgrade(), known.clone(), session.clone()) else { return };
            let (target, copy) = (target.clone(), copy.clone());
            runtime.spawn(async move {
                let mut known = known.lock().await;
                let Ok(bytes) = std::fs::read(&copy) else { return };
                // Some programs announce a change when they only open the file.
                if bytes == known.1 {
                    return;
                }
                let result = app.replace(&session, &target, bytes.clone(), known.0.clone()).await;
                let error = match result {
                    Ok((entry, _)) => {
                        *known = (entry, bytes);
                        None
                    }
                    Err(error) => Some(error),
                };
                (app.events)("sentBack", json!({ "session": session.id, "path": target, "error": error }));
            });
        })?;
        self.watches.lock().unwrap().insert(id, watch);
        // The tests have no program to open.
        if std::env::var_os("RIVFTP_NO_OPEN").is_none() {
            let file = file.clone();
            blocking(move || local::open(&file, true)).await?;
        }
        Ok(json!(file))
    }

    /// Sends every file of a folder as soon as it is saved.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn keep_sending(self: &Arc<Self>, args: &Value) -> Result<Value> {
        let session = self.session(args)?;
        let (folder, into): (PathBuf, String) = (field(args, "local")?, field(args, "remote")?);
        let root = folder.canonicalize()?;
        let (app, id) = (Arc::downgrade(self), format!("{}:folder", session.id));
        let runtime = tokio::runtime::Handle::current();
        let watch = crate::watch::start(&folder, move |files| {
            let Some(app) = app.upgrade() else { return };
            // What comes from the server does not go back to it.
            let ours = files.iter().filter(|file| !app.transfers.arrives(file));
            let items = ours.filter_map(|file| {
                let inside = file.parent()?.strip_prefix(&root).ok()?;
                let parts = inside.components().map(|part| part.as_os_str().to_string_lossy().into_owned());
                let into = parts.fold(into.clone(), |dir, part| crate::model::join(&dir, &part));
                Some(Item {
                    path: file.display().to_string(),
                    kind: Kind::File,
                    size: 0,
                    mtime: None,
                    into: Some(into),
                    name: None,
                })
            });
            let (items, ends): (Vec<Item>, _) = (items.collect(), Ends { session: session.clone(), source: None });
            runtime.spawn(async move {
                if let Err(error) = app.transfers.start(ends, Way::Upload, items, String::new(), Choice::Replace).await
                {
                    (app.events)("trouble", json!(error));
                }
            });
        })?;
        self.watches.lock().unwrap().insert(id.clone(), watch);
        Ok(json!(id))
    }

    /// Says goodbye to every server when the window closes.
    pub async fn shut_down(&self) {
        self.store.save_memo("queue", &json!(self.transfers.left())).ok();
        self.closing.store(true, std::sync::atomic::Ordering::Relaxed);
        // Copies opened in other programs are not left behind.
        std::fs::remove_dir_all(self.store.dir().join("open")).ok();
        self.shares.lock().unwrap().drain().for_each(|(_, stop)| stop.cancel());
        let sessions: Vec<_> = self.sessions.lock().unwrap().drain().map(|(_, session)| session).collect();
        for session in sessions {
            let _ = tokio::time::timeout(Duration::from_secs(2), session.close()).await;
        }
    }

    pub fn data_dir(&self) -> &Path {
        self.store.dir()
    }
}

/// The bin that fits this path, when there can be one.
fn bin_of(session: &Session, path: &str) -> Option<String> {
    if session.profile.looks_like_console() {
        trash_bin::console_folder(path)
    } else {
        Some(trash_bin::folder(&session.home))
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
