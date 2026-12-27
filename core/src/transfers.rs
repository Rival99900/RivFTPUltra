//! The transfer queue: several files at once, resume after a cut, questions before replacing.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::fs;
use tokio::io::AsyncSeekExt;
use tokio::sync::oneshot;

use crate::api::Events;
use crate::error::{Error, Result};
use crate::local::{free_name, safe_name, set_modified};
use crate::model::{Entry, Kind, base_name, join, parent};
use crate::remote::{Progress, Remote, Throttle};
use crate::session::{Session, walk};

const TRIES: u32 = 4;
/// A download gets its real name only once it is complete.
const PART: &str = ".rivpart";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    Download,
    Upload,
    /// From one server to another, through the memory of this computer.
    Relay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Waiting,
    /// A file with this name is already there: the user decides.
    Conflict,
    Running,
    Paused,
    Done,
    Skipped,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    #[default]
    Ask,
    Replace,
    Skip,
    Rename,
    /// Continue a file that was cut.
    Resume,
    /// Replace only when the source is more recent.
    Newer,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: u64,
    pub session: String,
    /// The server the file comes from, for a relay. `local` is then its path there.
    pub from: Option<String>,
    pub way: Way,
    pub name: String,
    pub local: PathBuf,
    pub remote: String,
    pub size: u64,
    pub done: u64,
    pub speed: u64,
    pub state: State,
    pub error: Option<Error>,
    pub tries: u32,
    pub mtime: Option<i64>,
    /// The server gave the same SHA-256 as the source.
    pub verified: bool,
    /// The file already at the destination.
    pub existing: Option<Entry>,
}

struct Job {
    info: Mutex<Info>,
    progress: Mutex<Progress>,
    answer: Mutex<Option<oneshot::Sender<Choice>>>,
    /// The user (or the rule) already said what to do with the existing file.
    decided: AtomicBool,
    /// The destination holds the start of this very file, so it can be continued. Without this
    /// check, a retry could glue the end of the new file to the start of an old one.
    begun: AtomicBool,
    session: Arc<Session>,
    source: Option<Arc<Session>>,
}

impl Job {
    fn info(&self) -> Info {
        self.info.lock().unwrap().clone()
    }

    fn touches(&self, session: &str) -> bool {
        self.session.id == session || self.source.as_ref().is_some_and(|source| source.id == session)
    }

    fn state(&self) -> State {
        self.info.lock().unwrap().state
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    pub path: String,
    pub kind: Kind,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime: Option<i64>,
    /// Exact destination folder, for files that come from a comparison.
    #[serde(default)]
    pub into: Option<String>,
}

/// Where a file comes from and where it goes.
struct Trip {
    way: Way,
    local: PathBuf,
    remote: String,
    size: u64,
    mtime: Option<i64>,
    existing: Option<Entry>,
}

/// The two ends of a transfer.
#[derive(Clone)]
pub struct Ends {
    pub session: Arc<Session>,
    pub source: Option<Arc<Session>>,
}

pub struct Transfers {
    jobs: Mutex<BTreeMap<u64, Arc<Job>>>,
    next: AtomicU64,
    changed: Mutex<HashSet<u64>>,
    events: Events,
    pub throttle: Arc<Throttle>,
    /// Compare the content after each transfer, when the server can.
    pub verify: AtomicBool,
    /// Leave behind what systems scatter in folders, such as `Thumbs.db`.
    pub skip_junk: AtomicBool,
}

impl Transfers {
    pub fn new(events: Events) -> Arc<Self> {
        Arc::new(Self {
            jobs: Mutex::default(),
            next: AtomicU64::new(1),
            changed: Mutex::default(),
            events,
            throttle: Arc::default(),
            verify: AtomicBool::new(false),
            skip_junk: AtomicBool::new(false),
        })
    }

    fn progress(&self) -> Progress {
        Progress { throttle: self.throttle.clone(), ..Default::default() }
    }

    /// Tells the interface what moved, four times per second at most.
    pub fn report(self: &Arc<Self>) {
        let transfers = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut before: HashMap<u64, (u64, Instant)> = HashMap::new();
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let Some(transfers) = transfers.upgrade() else { return };
                let mut changed = std::mem::take(&mut *transfers.changed.lock().unwrap());
                let jobs: Vec<_> = transfers.jobs.lock().unwrap().values().cloned().collect();
                let mut out = Vec::new();
                for job in jobs {
                    let moved = job.progress.lock().unwrap().done.load(Ordering::Relaxed);
                    let mut info = job.info.lock().unwrap();
                    if info.state == State::Running {
                        let (last, at) = before.entry(info.id).or_insert((moved, Instant::now()));
                        let elapsed = at.elapsed().as_secs_f64();
                        if elapsed > 0.2 {
                            let speed = moved.saturating_sub(*last) as f64 / elapsed;
                            // Smoothed, so the number can be read.
                            info.speed = (info.speed as f64 * 0.7 + speed * 0.3) as u64;
                            (*last, *at) = (moved, Instant::now());
                        }
                        info.done = moved;
                        changed.insert(info.id);
                    } else {
                        before.remove(&info.id);
                    }
                    if changed.contains(&info.id) {
                        out.push(info.clone());
                    }
                }
                if !out.is_empty() {
                    (transfers.events)("transfers", json!(out));
                }
            }
        });
    }

    fn touch(&self, job: &Job) {
        let id = job.info.lock().unwrap().id;
        self.changed.lock().unwrap().insert(id);
    }

    fn set(&self, job: &Job, state: State, error: Option<Error>) {
        {
            let mut info = job.info.lock().unwrap();
            info.state = state;
            info.error = error;
            if state != State::Running {
                info.speed = 0;
            }
        }
        self.touch(job);
    }

    pub fn list(&self) -> Value {
        json!(self.jobs.lock().unwrap().values().map(|job| job.info()).collect::<Vec<_>>())
    }

    fn find(&self, ids: &[u64]) -> Vec<Arc<Job>> {
        let jobs = self.jobs.lock().unwrap();
        ids.iter().filter_map(|id| jobs.get(id).cloned()).collect()
    }

    pub fn answer(&self, ids: &[u64], choice: Choice) {
        for job in self.find(ids) {
            if let Some(answer) = job.answer.lock().unwrap().take() {
                answer.send(choice).ok();
            }
        }
    }

    pub fn stop(self: &Arc<Self>, ids: &[u64], state: State) {
        for job in self.find(ids) {
            if job.state() == State::Paused && state == State::Cancelled {
                // Nothing is running any more, so nobody else would clean up.
                let (transfers, job) = (self.clone(), job.clone());
                tokio::spawn(async move { transfers.forget_part(&job).await });
            }
            if matches!(job.state(), State::Waiting | State::Running | State::Conflict | State::Paused) {
                self.set(&job, state, None);
                job.progress.lock().unwrap().cancel.cancel();
            }
        }
    }

    pub fn stop_session(self: &Arc<Self>, session: &str) {
        let jobs = self.jobs.lock().unwrap();
        let ids: Vec<u64> = jobs.iter().filter(|(_, job)| job.touches(session)).map(|(id, _)| *id).collect();
        drop(jobs);
        self.stop(&ids, State::Cancelled);
    }

    /// Continues paused, failed or cancelled transfers from where they stopped.
    pub fn resume(self: &Arc<Self>, ids: &[u64]) {
        for job in self.find(ids) {
            if matches!(job.state(), State::Paused | State::Failed | State::Cancelled) {
                *job.progress.lock().unwrap() = self.progress();
                self.set(&job, State::Waiting, None);
                let choice = if job.decided.load(Ordering::Relaxed) { Choice::Replace } else { Choice::Ask };
                tokio::spawn(self.clone().work(job, choice));
            }
        }
    }

    pub fn clear(&self) {
        self.jobs
            .lock()
            .unwrap()
            .retain(|_, job| !matches!(job.state(), State::Done | State::Skipped | State::Cancelled));
    }

    // ---------------------------------------------------------------- preparing

    pub async fn start(
        self: &Arc<Self>,
        ends: Ends,
        way: Way,
        items: Vec<Item>,
        into: String,
        choice: Choice,
    ) -> Result<usize> {
        // A file that was chosen by hand always goes.
        let chosen: HashSet<String> = items.iter().map(|item| base_name(&item.path).to_owned()).collect();
        let mut remote = ends.session.borrow().await?;
        let trips = match (way, &ends.source) {
            (Way::Download, _) => plan_downloads(&mut remote, items, PathBuf::from(into)).await,
            (Way::Upload, _) => plan_uploads(&mut remote, items, into).await,
            (Way::Relay, Some(source)) => {
                let mut from = source.borrow().await?;
                let trips = plan_relays(&mut from, &mut remote, items, into).await;
                source.give_back(from);
                let (a, b) = (&source.profile, &ends.session.profile);
                let same_server = a.host == b.host && a.port() == b.port() && a.user == b.user;
                match trips {
                    // A file copied onto itself would be emptied.
                    Ok(trips) if same_server && trips.iter().any(|trip| trip.local == Path::new(&trip.remote)) => {
                        Err(Error::new("same_place", ""))
                    }
                    trips => trips,
                }
            }
            (Way::Relay, None) => Err(Error::new("bad_request", "source")),
        };
        ends.session.give_back(remote);
        let mut trips = trips?;
        if self.skip_junk.load(Ordering::Relaxed) {
            trips.retain(|trip| {
                let name = base_name(&trip.remote);
                !crate::insight::is_junk(name) || chosen.contains(name)
            });
        }
        let count = trips.len();
        for trip in trips {
            self.launch(&ends, trip, choice);
        }
        Ok(count)
    }

    fn launch(self: &Arc<Self>, ends: &Ends, trip: Trip, choice: Choice) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let info = Info {
            id,
            session: ends.session.id.clone(),
            from: ends.source.as_ref().map(|source| source.id.clone()),
            way: trip.way,
            name: base_name(&trip.remote).to_owned(),
            local: trip.local,
            remote: trip.remote,
            size: trip.size,
            done: 0,
            speed: 0,
            state: State::Waiting,
            error: None,
            tries: 0,
            mtime: trip.mtime,
            verified: false,
            existing: trip.existing,
        };
        let job = Arc::new(Job {
            info: Mutex::new(info),
            progress: Mutex::new(self.progress()),
            answer: Mutex::default(),
            decided: AtomicBool::new(false),
            begun: AtomicBool::new(false),
            session: ends.session.clone(),
            source: ends.source.clone(),
        });
        self.jobs.lock().unwrap().insert(id, job.clone());
        self.touch(&job);
        tokio::spawn(self.clone().work(job, choice));
    }

    // ---------------------------------------------------------------- working

    async fn work(self: Arc<Self>, job: Arc<Job>, mut choice: Choice) {
        let cancel = job.progress.lock().unwrap().cancel.clone();
        if job.info().existing.is_some() && choice == Choice::Ask {
            let (send, receive) = oneshot::channel();
            *job.answer.lock().unwrap() = Some(send);
            self.set(&job, State::Conflict, None);
            choice = tokio::select! {
                () = cancel.cancelled() => return,
                answer = receive => answer.unwrap_or(Choice::Skip),
            };
            self.set(&job, State::Waiting, None);
        }
        if !self.decide(&job, choice).await {
            self.set(&job, State::Skipped, None);
            return;
        }

        job.decided.store(true, Ordering::Relaxed);
        if choice == Choice::Resume {
            job.begun.store(true, Ordering::Relaxed);
        }
        for attempt in 1..=TRIES {
            let slots = job.session.slots.clone();
            let slot = tokio::select! {
                () = cancel.cancelled() => return,
                slot = slots.acquire_owned() => slot.expect("the slots are never closed"),
            };
            if cancel.is_cancelled() {
                return;
            }
            job.info.lock().unwrap().tries = attempt;
            self.set(&job, State::Running, None);
            let result = self.carry(&job).await;
            let error = match result {
                Ok(()) => {
                    let mut info = job.info.lock().unwrap();
                    info.done = info.size;
                    drop(info);
                    self.set(&job, State::Done, None);
                    return;
                }
                Err(error) => error,
            };
            if cancel.is_cancelled() {
                // Paused or cancelled: the state was set by whoever asked.
                if job.state() == State::Cancelled {
                    self.forget_part(&job).await;
                }
                self.touch(&job);
                return;
            }
            if error.code == "too_many" && job.session.shrink() {
                // The server takes fewer connections than planned: work with one less.
                slot.forget();
            } else {
                drop(slot);
            }
            if !error.is_connection() || attempt == TRIES {
                self.set(&job, State::Failed, Some(error));
                return;
            }
            self.set(&job, State::Waiting, Some(error));
            tokio::select! {
                () = cancel.cancelled() => return,
                () = tokio::time::sleep(Duration::from_secs(u64::from(attempt * attempt))) => {}
            }
        }
    }

    /// A cancelled download leaves nothing behind.
    async fn forget_part(&self, job: &Job) {
        let info = job.info();
        if info.way == Way::Download {
            fs::remove_file(part_of(&info.local)).await.ok();
            job.begun.store(false, Ordering::Relaxed);
        }
    }

    /// Applies the answer given for a file that already exists. False means skip.
    async fn decide(&self, job: &Job, choice: Choice) -> bool {
        let info = job.info();
        let Some(existing) = &info.existing else { return true };
        match choice {
            Choice::Skip => false,
            Choice::Newer => match (info.mtime, existing.mtime) {
                (Some(new), Some(old)) => new > old + 2,
                _ => info.size != existing.size,
            },
            Choice::Rename => {
                let mut taken: HashSet<String> = HashSet::from([info.name.clone()]);
                let name = match info.way {
                    Way::Download => {
                        let folder = info.local.parent().unwrap_or(Path::new("")).to_owned();
                        let name = info.local.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        free_name(&name, |name| folder.join(name).exists())
                    }
                    Way::Upload | Way::Relay => {
                        if let Ok(entries) = job.session.list(parent(&info.remote)).await {
                            taken.extend(entries.into_iter().map(|entry| entry.name));
                        }
                        free_name(&info.name, |name| taken.contains(name))
                    }
                };
                let mut slot = job.info.lock().unwrap();
                match info.way {
                    Way::Download => slot.local = info.local.with_file_name(&name),
                    Way::Upload | Way::Relay => slot.remote = join(parent(&info.remote), &name),
                }
                slot.name = name;
                slot.existing = None;
                true
            }
            Choice::Ask | Choice::Replace | Choice::Resume => true,
        }
    }

    async fn carry(&self, job: &Job) -> Result<()> {
        let mut remote = job.session.borrow().await?;
        let info = job.info();
        let progress = job.progress.lock().unwrap().clone();
        progress.done.store(0, Ordering::Relaxed);
        let resume = job.begun.load(Ordering::Relaxed) && remote.info().can_resume;
        let verify = self.verify.load(Ordering::Relaxed);
        let result = match (info.way, &job.source) {
            (Way::Download, _) => download(&mut remote, &info, &progress, resume, verify, job).await,
            (Way::Upload, _) => upload(&mut remote, &info, &progress, resume, verify, job).await,
            (Way::Relay, Some(source)) => {
                let mut from = source.borrow().await?;
                let done = relay(&mut from, &mut remote, &info, &progress, resume, verify, job).await;
                // After an error, nobody knows on which side a file was left open.
                if done.is_ok() {
                    source.give_back(from);
                } else {
                    return done;
                }
                done
            }
            (Way::Relay, None) => Err(Error::new("bad_request", "source")),
        };
        if progress.done.load(Ordering::Relaxed) > 0 {
            job.begun.store(true, Ordering::Relaxed);
        }
        match &result {
            // After a stop in the middle of a file, the connection still carries leftovers.
            Err(error) if error.code == "cancelled" || error.is_connection() => {}
            _ => job.session.give_back(remote),
        }
        result
    }
}

fn part_of(local: &Path) -> PathBuf {
    let mut part = local.as_os_str().to_owned();
    part.push(PART);
    part.into()
}

async fn download(
    remote: &mut Remote,
    info: &Info,
    progress: &Progress,
    resume: bool,
    verify: bool,
    job: &Job,
) -> Result<()> {
    let mut size = info.size;
    if let Some(entry) = remote.stat(&info.remote).await?.filter(|entry| entry.size > 0) {
        size = entry.size;
        job.info.lock().unwrap().size = size;
    }
    let part = part_of(&info.local);
    if resume && !part.exists() && info.existing.as_ref().is_some_and(|entry| entry.size < size) {
        // Continue a file that another program left unfinished.
        fs::copy(&info.local, &part).await?;
    }
    let have = fs::metadata(&part).await.map_or(0, |info| info.len());
    let offset = if resume && have <= size { have } else { 0 };
    let mut file = fs::File::options().create(true).write(true).truncate(offset == 0).open(&part).await?;
    file.seek(std::io::SeekFrom::Start(offset)).await?;
    progress.done.store(offset, Ordering::Relaxed);
    if offset < size || size == 0 {
        match remote.download(&info.remote, offset, &mut file, progress).await {
            Err(error) if error.code == "no_resume" => {
                file.set_len(0).await?;
                file.seek(std::io::SeekFrom::Start(0)).await?;
                progress.done.store(0, Ordering::Relaxed);
                remote.download(&info.remote, 0, &mut file, progress).await?;
            }
            other => other?,
        }
    }
    file.sync_all().await?;
    drop(file);
    let got = fs::metadata(&part).await?.len();
    if size > 0 && got != size {
        return Err(Error::new("size_mismatch", format!("{got} / {size}")));
    }
    job.info.lock().unwrap().size = got;
    if verify {
        same_content(sha256(part.clone()).await?, remote.sha256(&info.remote).await?, job)?;
    }
    if let Some(at) = info.mtime {
        set_modified(&part, at).ok();
    }
    Ok(fs::rename(&part, &info.local).await?)
}

async fn upload(
    remote: &mut Remote,
    info: &Info,
    progress: &Progress,
    resume: bool,
    verify: bool,
    job: &Job,
) -> Result<()> {
    let mut file = fs::File::open(&info.local).await?;
    let size = file.metadata().await?.len();
    job.info.lock().unwrap().size = size;
    let have = if resume { remote.stat(&info.remote).await?.map_or(0, |entry| entry.size) } else { 0 };
    let offset = if have <= size { have } else { 0 };
    file.seek(std::io::SeekFrom::Start(offset)).await?;
    progress.done.store(offset, Ordering::Relaxed);
    if offset < size || size == 0 || offset == 0 {
        match remote.upload(&info.remote, offset, &mut file, progress).await {
            Err(error) if error.code == "no_resume" => {
                file.seek(std::io::SeekFrom::Start(0)).await?;
                progress.done.store(0, Ordering::Relaxed);
                remote.upload(&info.remote, 0, &mut file, progress).await?;
            }
            other => other?,
        }
    }
    arrived(remote, info, size).await?;
    if verify {
        same_content(sha256(info.local.clone()).await?, remote.sha256(&info.remote).await?, job)?;
    }
    Ok(())
}

/// One server gives, the other takes, and the file never touches the disk of this computer.
async fn relay(
    from: &mut Remote,
    to: &mut Remote,
    info: &Info,
    progress: &Progress,
    resume: bool,
    verify: bool,
    job: &Job,
) -> Result<()> {
    let source = info.local.to_string_lossy().into_owned();
    let size = from.stat(&source).await?.map_or(info.size, |entry| entry.size.max(info.size));
    job.info.lock().unwrap().size = size;
    let resume = resume && from.info().can_resume;
    let have = if resume { to.stat(&info.remote).await?.map_or(0, |entry| entry.size) } else { 0 };
    let offset = if have <= size { have } else { 0 };
    progress.done.store(offset, Ordering::Relaxed);
    if offset < size || offset == 0 {
        let (mut enter, mut exit) = tokio::io::duplex(1 << 20);
        // Only what the second server received counts.
        let quiet = Progress { cancel: progress.cancel.clone(), ..Default::default() };
        let give = async {
            from.download(&source, offset, &mut enter, &quiet).await?;
            drop(enter);
            Ok(())
        };
        tokio::try_join!(give, to.upload(&info.remote, offset, &mut exit, progress))?;
    }
    arrived(to, info, size).await?;
    if verify && let Some(hash) = from.sha256(&source).await? {
        same_content(hash, to.sha256(&info.remote).await?, job)?;
    }
    Ok(())
}

/// Checks the size of what was sent, and gives it the date of the original.
async fn arrived(remote: &mut Remote, info: &Info, size: u64) -> Result<()> {
    if let Some(sent) = remote.stat(&info.remote).await?
        && sent.size != size
        && sent.size > 0
    {
        return Err(Error::new("size_mismatch", format!("{} / {size}", sent.size)));
    }
    if let Some(at) = info.mtime {
        // Keeping the date is a comfort, not a reason to fail.
        match remote.set_time(&info.remote, at).await {
            Err(error) if error.is_connection() => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

fn same_content(here: String, there: Option<String>, job: &Job) -> Result<()> {
    match there {
        Some(there) if there != here => Err(Error::new("content_mismatch", format!("{here} / {there}"))),
        Some(_) => {
            job.info.lock().unwrap().verified = true;
            Ok(())
        }
        None => Ok(()),
    }
}

async fn sha256(path: PathBuf) -> Result<String> {
    let hash = tokio::task::spawn_blocking(move || crate::tools::fingerprint_here(&path));
    hash.await.map_err(|error| Error::new("system", error.to_string()))?
}

async fn plan_downloads(remote: &mut Remote, items: Vec<Item>, into: PathBuf) -> Result<Vec<Trip>> {
    let mut trips = Vec::new();
    let mut add = |local: PathBuf, remote: String, size: u64, mtime: Option<i64>| {
        let existing = std::fs::metadata(&local).ok();
        let existing = existing.map(|info| crate::local::describe(base_name(&remote).to_owned(), &local, &info));
        trips.push(Trip { way: Way::Download, local, remote, size, mtime, existing });
    };
    for item in items {
        let into = item.into.as_ref().map_or_else(|| into.clone(), PathBuf::from);
        let name = safe_name(base_name(&item.path), cfg!(windows));
        if !is_dir(remote, &item).await? {
            fs::create_dir_all(&into).await?;
            add(into.join(name), item.path, item.size, item.mtime);
            continue;
        }
        let root = into.join(&name);
        for (inside, dir, entries) in tree(remote, &item.path).await? {
            let parts = inside.split('/').filter(|part| !part.is_empty());
            let here = parts.fold(root.clone(), |path, part| path.join(safe_name(part, cfg!(windows))));
            fs::create_dir_all(&here).await?;
            for entry in entries.into_iter().filter(|entry| entry.kind == Kind::File) {
                let local = here.join(safe_name(&entry.name, cfg!(windows)));
                add(local, join(&dir, &entry.name), entry.size, entry.mtime);
            }
        }
    }
    Ok(trips)
}

/// A link may lead to a folder or to a file: only the server knows.
async fn is_dir(remote: &mut Remote, item: &Item) -> Result<bool> {
    Ok(match item.kind {
        Kind::Link => remote.stat(&item.path).await?.is_some_and(|entry| entry.kind == Kind::Dir),
        kind => kind == Kind::Dir,
    })
}

/// Every folder under `root`: its path from the root, its full path, and what it holds.
async fn tree(remote: &mut Remote, root: &str) -> Result<Vec<(String, String, Vec<Entry>)>> {
    let mut found = Vec::new();
    walk(remote, root, &Progress::default(), |dir, entries| {
        found.push((dir[root.len().min(dir.len())..].to_owned(), dir.to_owned(), entries.to_vec()));
        true
    })
    .await?;
    Ok(found)
}

async fn plan_uploads(remote: &mut Remote, items: Vec<Item>, into: String) -> Result<Vec<Trip>> {
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    let mut there = There::default();
    for item in items {
        let target = item.into.clone().unwrap_or_else(|| into.clone());
        if item.into.is_some() {
            there.make(remote, &target).await?;
        }
        let mut todo = vec![(PathBuf::from(&item.path), target)];
        while let Some((path, into)) = todo.pop() {
            let info = fs::metadata(&path).await?;
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let target = join(&into, &name);
            if !info.is_dir() {
                files.push((path, target));
                continue;
            }
            there.make(remote, &target).await?;
            let mut inside = fs::read_dir(&path).await?;
            while let Some(child) = inside.next_entry().await? {
                // Links are not followed, they could loop.
                if !child.file_type().await?.is_symlink() {
                    todo.push((child.path(), target.clone()));
                }
            }
        }
    }
    let mut trips = Vec::with_capacity(files.len());
    for (local, target) in files {
        let info = fs::metadata(&local).await?;
        let (size, mtime) = (info.len(), crate::local::modified(&info));
        let existing = there.find(remote, &target).await?;
        trips.push(Trip { way: Way::Upload, local, remote: target, size, mtime, existing });
    }
    Ok(trips)
}

async fn plan_relays(from: &mut Remote, to: &mut Remote, items: Vec<Item>, into: String) -> Result<Vec<Trip>> {
    let mut there = There::default();
    let mut trips = Vec::new();
    for item in items {
        let into = item.into.clone().unwrap_or_else(|| into.clone());
        let target = join(&into, base_name(&item.path));
        let mut files = Vec::new();
        if is_dir(from, &item).await? {
            for (inside, dir, entries) in tree(from, &item.path).await? {
                let place =
                    format!("{target}{}", if inside.is_empty() { "" } else { "/" }) + inside.trim_start_matches('/');
                there.make(to, &place).await?;
                for entry in entries.into_iter().filter(|entry| entry.kind == Kind::File) {
                    files.push((join(&dir, &entry.name), join(&place, &entry.name), entry.size, entry.mtime));
                }
            }
        } else {
            files.push((item.path, target, item.size, item.mtime));
        }
        for (source, remote, size, mtime) in files {
            let existing = there.find(to, &remote).await?;
            trips.push(Trip { way: Way::Relay, local: source.into(), remote, size, mtime, existing });
        }
    }
    Ok(trips)
}

/// What the destination already holds. Each folder is only listed once.
#[derive(Default)]
struct There(HashMap<String, HashMap<String, Entry>>);

impl There {
    /// False when the folder does not exist or cannot be read.
    async fn look(&mut self, remote: &mut Remote, dir: &str) -> Result<bool> {
        if self.0.contains_key(dir) {
            return Ok(true);
        }
        match remote.list(dir).await {
            Ok(entries) => {
                let names = entries.into_iter().map(|entry| (entry.name.clone(), entry)).collect();
                self.0.insert(dir.to_owned(), names);
                Ok(true)
            }
            Err(error) if error.is_connection() => Err(error),
            Err(_) => Ok(false),
        }
    }

    async fn find(&mut self, remote: &mut Remote, path: &str) -> Result<Option<Entry>> {
        self.look(remote, parent(path)).await?;
        Ok(self.0.get(parent(path)).and_then(|names| names.get(base_name(path))).cloned())
    }

    async fn make(&mut self, remote: &mut Remote, dir: &str) -> Result<()> {
        let mut missing = Vec::new();
        let mut at = dir.to_owned();
        while at != "/" && !self.look(remote, &at).await? {
            missing.push(at.clone());
            at = parent(&at).to_owned();
        }
        for dir in missing.into_iter().rev() {
            remote.make_dir(&dir).await?;
            self.0.insert(dir, HashMap::new());
        }
        Ok(())
    }
}
