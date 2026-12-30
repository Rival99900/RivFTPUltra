//! The transfer queue: several files at once, resume after a cut, questions before replacing.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::fs;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{OwnedSemaphorePermit, oneshot};

use crate::api::Events;
use crate::error::{Error, Result};
use crate::local::{free_name, safe_name, set_modified};
use crate::model::{Entry, Kind, base_name, join, parent};
use crate::remote::{Progress, Remote, Throttle};
use crate::session::{Session, walk};

const TRIES: u32 = 4;
/// How long a finished file waits for another program, such as an antivirus, to let go of its place.
const PATIENCE: [u64; 6] = [0, 100, 300, 700, 1500, 3000];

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
    /// The server announced this size, and always sends another one.
    pub announced: Option<u64>,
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
    /// Where a download is written, once it is known, and whether it can be thrown away.
    place: Mutex<Option<(PathBuf, bool)>>,
    /// How much a server sent the first time, when it was less than it announced.
    short: Mutex<Option<u64>>,
    /// A finished transfer gives its turn to this one.
    turn: Mutex<Option<oneshot::Sender<OwnedSemaphorePermit>>>,
    /// The highest goes first. Zero for everyone until someone is pushed forward.
    rank: AtomicU64,
    ended: Mutex<Option<Instant>>,
    session: Arc<Session>,
    source: Option<Arc<Session>>,
}

/// What stays behind when a folder is sent or received.
#[derive(Default, Clone)]
pub struct Skip {
    pub junk: bool,
    /// Such as `*.psd` or `node_modules`.
    pub patterns: Vec<String>,
}

impl Skip {
    pub fn wants(&self, name: &str) -> bool {
        !(self.junk && crate::insight::is_junk(name)
            || self.patterns.iter().any(|pattern| crate::tools::is_named(pattern, name)))
    }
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
    /// Another name at the destination, for a transfer that starts again after a restart.
    #[serde(default)]
    pub name: Option<String>,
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
    pub skip: Mutex<Skip>,
    /// Where a file waits when its real place still holds an older one.
    drafts: PathBuf,
}

impl Transfers {
    pub fn new(events: Events, drafts: PathBuf) -> Arc<Self> {
        forget_old_drafts(&drafts);
        Arc::new(Self {
            jobs: Mutex::default(),
            next: AtomicU64::new(1),
            changed: Mutex::default(),
            events,
            throttle: Arc::default(),
            verify: AtomicBool::new(false),
            skip: Mutex::default(),
            drafts,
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

    /// This file is being written by a download, or was a moment ago.
    pub fn arrives(&self, path: &Path) -> bool {
        self.jobs.lock().unwrap().values().any(|job| {
            let info = job.info.lock().unwrap();
            let fresh = info.state == State::Running
                || job.ended.lock().unwrap().is_some_and(|at| at.elapsed() < Duration::from_secs(5));
            // The watch answers with real paths.
            info.way == Way::Download && fresh && info.local.canonicalize().is_ok_and(|local| local == path)
        })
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
        if way != Way::Download && ends.session.read_only.load(Ordering::Relaxed) {
            return Err(Error::new("read_only", ""));
        }
        // A file that was chosen by hand always goes: only what is inside the folders is sorted out.
        let skip = self.skip.lock().unwrap().clone();
        let place = into.clone();
        let mut remote = ends.session.borrow().await?;
        let trips = match (way, &ends.source) {
            (Way::Download, _) => plan_downloads(&mut remote, items, PathBuf::from(into), &skip).await,
            (Way::Upload, _) => plan_uploads(&mut remote, items, into, &skip).await,
            (Way::Relay, Some(source)) => {
                let mut from = source.borrow().await?;
                let trips = plan_relays(&mut from, &mut remote, items, into, &skip).await;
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
        let room = match (&trips, way) {
            (Ok(trips), Way::Download) => {
                check_room(trips, disk_of(trips).and_then(|at| fs4::available_space(at).ok()))
            }
            (Ok(trips), _) => match remote.space(&place).await {
                Ok(space) => check_room(trips, space.map(|(free, _)| free)),
                // A server that cannot tell does not stop anything.
                Err(_) => Ok(()),
            },
            _ => Ok(()),
        };
        ends.session.give_back(remote);
        room?;
        let trips = trips?;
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
            announced: None,
            existing: trip.existing,
        };
        let job = Arc::new(Job {
            info: Mutex::new(info),
            progress: Mutex::new(self.progress()),
            answer: Mutex::default(),
            decided: AtomicBool::new(false),
            begun: AtomicBool::new(false),
            place: Mutex::default(),
            short: Mutex::default(),
            turn: Mutex::default(),
            rank: AtomicU64::new(0),
            ended: Mutex::default(),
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
                // After a pause, the next question takes the place of this one, which then looks
                // like an answer: the pause must be seen first.
                biased;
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
            let slot = tokio::select! {
                () = cancel.cancelled() => return,
                slot = self.wait_for_turn(&job) => slot,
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
                    *job.ended.lock().unwrap() = Some(Instant::now());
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

    /// One place among the few files that travel together. Whoever gets a place first offers it to
    /// the one that was pushed forward.
    async fn wait_for_turn(&self, job: &Arc<Job>) -> OwnedSemaphorePermit {
        loop {
            let (send, receive) = oneshot::channel();
            *job.turn.lock().unwrap() = Some(send);
            let slot = tokio::select! {
                biased;
                Ok(slot) = receive => return slot,
                slot = job.session.slots.clone().acquire_owned() => slot.expect("the slots are never closed"),
            };
            // Someone may have given a place in the meantime: this one goes back by itself.
            job.turn.lock().unwrap().take();
            let rank = job.rank.load(Ordering::Relaxed);
            let first = {
                let jobs = self.jobs.lock().unwrap();
                let same = |other: &&Arc<Job>| {
                    Arc::ptr_eq(&other.session, &job.session)
                        && other.state() == State::Waiting
                        && other.rank.load(Ordering::Relaxed) > rank
                };
                jobs.values().filter(same).max_by_key(|other| other.rank.load(Ordering::Relaxed)).cloned()
            };
            let Some(turn) = first.and_then(|first| first.turn.lock().unwrap().take()) else { return slot };
            if let Err(slot) = turn.send(slot) {
                return slot;
            }
        }
    }

    /// The next free place goes to these transfers.
    pub fn push_forward(&self, ids: &[u64]) {
        let highest = self.jobs.lock().unwrap().values().map(|job| job.rank.load(Ordering::Relaxed)).max();
        for (step, job) in self.find(ids).into_iter().rev().enumerate() {
            job.rank.store(highest.unwrap_or(0) + 1 + step as u64, Ordering::Relaxed);
        }
    }

    /// What was not finished, so that it can start again another day.
    pub fn left(&self) -> Vec<Value> {
        let jobs: Vec<_> = self.jobs.lock().unwrap().values().cloned().collect();
        let unfinished = |job: &Arc<Job>| {
            let profile = &job.session.profile;
            let stopped = matches!(job.state(), State::Done | State::Skipped | State::Cancelled);
            (!stopped && job.source.is_none() && !profile.id.is_empty()).then(|| {
                let info = job.info();
                // A transfer that is being stopped has not said yet how far it went.
                let moved = job.progress.lock().unwrap().done.load(Ordering::Relaxed) > 0;
                let begun = (moved || job.begun.load(Ordering::Relaxed)) && job.session.info.can_resume;
                let here = job.place.lock().unwrap().as_ref().is_none_or(|(place, _)| *place == info.local);
                let choice = match (begun && here, job.decided.load(Ordering::Relaxed)) {
                    (true, _) => "resume",
                    (_, true) => "replace",
                    _ => "ask",
                };
                json!({
                    "profile": profile.id, "way": info.way, "local": info.local, "remote": info.remote,
                    "size": info.size, "mtime": info.mtime, "choice": choice,
                })
            })
        };
        jobs.iter().filter_map(unfinished).collect()
    }

    /// A cancelled download leaves nothing behind.
    async fn forget_part(&self, job: &Job) {
        let place = job.place.lock().unwrap().take();
        if let Some((place, true)) = place {
            fs::remove_file(place).await.ok();
        }
        job.begun.store(false, Ordering::Relaxed);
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
        // The server may have been locked since the list was made.
        if job.info().way != Way::Download && job.session.read_only.load(Ordering::Relaxed) {
            return Err(Error::new("read_only", ""));
        }
        let mut remote = job.session.borrow().await?;
        let info = job.info();
        let progress = job.progress.lock().unwrap().clone();
        progress.done.store(0, Ordering::Relaxed);
        let begun = job.begun.load(Ordering::Relaxed);
        let resume = begun && remote.info().can_resume;
        let verify = self.verify.load(Ordering::Relaxed);
        let mut spent = false;
        let result = match (info.way, &job.source) {
            (Way::Download, _) => {
                let done = self.download(&mut remote, &info, &progress, begun, verify, job).await;
                done.map(|usable| spent = !usable)
            }
            (Way::Upload, _) => upload(&mut remote, &info, &progress, begun, verify, job).await,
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
            _ if spent => {}
            _ => job.session.give_back(remote),
        }
        result
    }

    /// Brings a file here, under its own name from the start. Only a file that replaces another one
    /// waits elsewhere, so that a cut leaves the old one whole. False when the connection is spent.
    async fn download(
        &self,
        remote: &mut Remote,
        info: &Info,
        progress: &Progress,
        begun: bool,
        verify: bool,
        job: &Job,
    ) -> Result<bool> {
        let mut size = info.size;
        if let Some(entry) = remote.stat(&info.remote).await?.filter(|entry| entry.size > 0) {
            size = entry.size;
            job.info.lock().unwrap().size = size;
        }
        let place = self.place_for(info, job, begun).await?;
        let local = job.info().local;
        let have = fs::metadata(&place).await.map_or(0, |info| info.len());
        let whole = begun && size > 0 && have == size;
        let offset = if whole || begun && remote.info().can_resume && have <= size { have } else { 0 };
        let mut usable = true;
        progress.done.store(offset, Ordering::Relaxed);
        if !whole {
            let mut file = fs::File::options().create(true).write(true).truncate(offset == 0).open(&place).await?;
            file.seek(std::io::SeekFrom::Start(offset)).await?;
            let mut result = remote.download(&info.remote, offset, &mut file, progress).await;
            if matches!(&result, Err(error) if error.code == "no_resume") {
                file.set_len(0).await?;
                file.seek(std::io::SeekFrom::Start(0)).await?;
                progress.done.store(0, Ordering::Relaxed);
                result = remote.download(&info.remote, 0, &mut file, progress).await;
            }
            file.flush().await?;
            match result {
                Ok(()) => {}
                // Every byte is here. Many consoles then hang up, or complain about nothing.
                Err(error)
                    if error.code != "cancelled" && size > 0 && progress.done.load(Ordering::Relaxed) == size =>
                {
                    usable = false;
                }
                Err(error) => return Err(error),
            }
        }
        let got = fs::metadata(&place).await?.len();
        if size > 0 && got < size {
            let before = job.short.lock().unwrap().replace(got);
            if before != Some(got) {
                // Cut without a word: once more, from the start.
                progress.done.store(0, Ordering::Relaxed);
                job.begun.store(false, Ordering::Relaxed);
                fs::File::create(&place).await?;
                return Err(Error::new("connection_lost", format!("{got} / {size}")));
            }
        }
        {
            let mut info = job.info.lock().unwrap();
            // Twice the same: this is the file, and the announcement was wrong.
            info.announced = (size > 0 && got != size).then_some(size);
            info.size = got;
        }
        if verify && usable {
            same_content(sha256(place.clone()).await?, remote.sha256(&info.remote).await?, job)?;
        }
        if let Some(at) = info.mtime {
            set_modified(&place, at).ok();
        }
        if place != local {
            settle(&place, &local).await?;
        }
        Ok(usable)
    }

    /// A small system disk must not stop a large file that goes to another one.
    async fn room_for_draft(&self, size: u64) -> bool {
        fs::create_dir_all(&self.drafts).await.is_ok()
            && fs4::available_space(&self.drafts).is_ok_and(|free| free > size.saturating_add(200 << 20))
    }

    /// Chooses where a download is written, once.
    async fn place_for(&self, info: &Info, job: &Job, begun: bool) -> Result<PathBuf> {
        if let Some((place, _)) = &*job.place.lock().unwrap() {
            return Ok(place.clone());
        }
        let choice = if begun {
            // The person asked to continue the file that is there: it stays theirs.
            (info.local.clone(), false)
        } else if info.existing.is_some() && self.room_for_draft(info.size).await {
            (self.drafts.join(format!("{}-{}", std::process::id(), info.id)), true)
        } else if info.existing.is_some() {
            (info.local.clone(), false)
        } else {
            let mut local = info.local.clone();
            // The name was free when the list was made. Another file may have taken it since, or
            // one that only differs by its capitals, which Windows and macOS do not tell apart.
            while let Err(error) = fs::File::create_new(&local).await {
                if error.kind() != std::io::ErrorKind::AlreadyExists {
                    return Err(error.into());
                }
                let folder = info.local.parent().unwrap_or(Path::new("")).to_owned();
                let name = local.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                let name = free_name(&name, |name| folder.join(name).exists());
                local = folder.join(&name);
                let mut info = job.info.lock().unwrap();
                (info.local, info.name) = (local.clone(), name);
            }
            (local, true)
        };
        *job.place.lock().unwrap() = Some(choice.clone());
        Ok(choice.0)
    }
}

/// Puts a finished file in the place of the older one.
async fn settle(from: &Path, to: &Path) -> Result<()> {
    let mut last = None;
    for wait in PATIENCE {
        tokio::time::sleep(Duration::from_millis(wait)).await;
        match fs::rename(from, to).await {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
                // Another disk: the copy replaces the old file only at the end.
                match fs::copy(from, to).await {
                    Ok(_) => {
                        if let Some(at) = fs::metadata(from).await.ok().and_then(|info| crate::local::modified(&info)) {
                            set_modified(to, at).ok();
                        }
                        fs::remove_file(from).await.ok();
                        return Ok(());
                    }
                    Err(error) => last = Some(error),
                }
            }
            Err(error) => last = Some(error),
        }
    }
    let words = last.map(|error| crate::error::system_words(&error)).unwrap_or_default();
    Err(Error::new("file_busy", words))
}

/// What a crash left behind. Recent files may belong to another window.
fn forget_old_drafts(drafts: &Path) {
    for item in std::fs::read_dir(drafts).into_iter().flatten().flatten() {
        let old = item
            .metadata()
            .and_then(|info| info.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > Duration::from_secs(2 * 86_400)));
        if old {
            std::fs::remove_file(item.path()).ok();
        }
    }
}

/// The first folder that exists on the way to the files.
fn disk_of(trips: &[Trip]) -> Option<&Path> {
    trips.first().and_then(|trip| trip.local.ancestors().skip(1).find(|folder| folder.is_dir()))
}

/// Better now than after an hour.
fn check_room(trips: &[Trip], free: Option<u64>) -> Result<()> {
    // A server that says zero usually does not know.
    let Some(free) = free.filter(|free| *free > 0) else { return Ok(()) };
    let need: u64 = trips.iter().filter(|trip| trip.existing.is_none()).map(|trip| trip.size).sum();
    if need > free {
        return Err(Error::new("no_room", "").with(json!({ "need": need, "free": free })));
    }
    Ok(())
}

async fn upload(
    remote: &mut Remote,
    info: &Info,
    progress: &Progress,
    begun: bool,
    verify: bool,
    job: &Job,
) -> Result<()> {
    let mut file = fs::File::open(&info.local).await?;
    let size = file.metadata().await?.len();
    job.info.lock().unwrap().size = size;
    // A server that hung up at the very end has the whole file, even if it cannot continue one.
    let have = if begun { remote.stat(&info.remote).await?.map_or(0, |entry| entry.size) } else { 0 };
    let offset = if have == size || remote.info().can_resume && have < size { have } else { 0 };
    file.seek(std::io::SeekFrom::Start(offset)).await?;
    progress.done.store(offset, Ordering::Relaxed);
    if offset < size || size == 0 || offset == 0 {
        let progress = &Progress { size: Some(size), ..progress.clone() };
        match remote.upload(&info.remote, offset, &mut file, progress).await {
            Err(error) if error.code == "no_resume" => {
                file.seek(std::io::SeekFrom::Start(0)).await?;
                progress.done.store(0, Ordering::Relaxed);
                remote.upload(&info.remote, 0, &mut file, progress).await?;
            }
            // Everything left, and only the last word went wrong: the size will tell.
            Err(error) if error.code == "server" && size > 0 && progress.done.load(Ordering::Relaxed) == size => {}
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
    // Some servers need a moment to write the end of the file on their disk.
    for wait in [0, 400, 1500] {
        tokio::time::sleep(Duration::from_millis(wait)).await;
        match remote.stat(&info.remote).await? {
            Some(sent) if sent.size != size && sent.size > 0 => {
                if wait == 1500 {
                    return Err(Error::new("size_mismatch", format!("{} / {size}", sent.size)));
                }
            }
            _ => break,
        }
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

async fn plan_downloads(remote: &mut Remote, items: Vec<Item>, into: PathBuf, skip: &Skip) -> Result<Vec<Trip>> {
    let mut trips = Vec::new();
    let mut add = |local: PathBuf, remote: String, size: u64, mtime: Option<i64>| {
        let existing = std::fs::metadata(&local).ok();
        let existing = existing.map(|info| crate::local::describe(base_name(&remote).to_owned(), &local, &info));
        trips.push(Trip { way: Way::Download, local, remote, size, mtime, existing });
    };
    for item in items {
        let into = item.into.as_ref().map_or_else(|| into.clone(), PathBuf::from);
        let name = safe_name(item.name.as_deref().unwrap_or(base_name(&item.path)), cfg!(windows));
        if !is_dir(remote, &item).await? {
            fs::create_dir_all(&into).await?;
            add(into.join(name), item.path, item.size, item.mtime);
            continue;
        }
        let root = into.join(&name);
        for (inside, dir, entries) in tree(remote, &item.path, skip).await? {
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
async fn tree(remote: &mut Remote, root: &str, skip: &Skip) -> Result<Vec<(String, String, Vec<Entry>)>> {
    let mut found = Vec::new();
    walk(remote, root, &Progress::default(), |dir, entries| {
        let inside = &dir[root.len().min(dir.len())..];
        if inside.split('/').any(|name| !name.is_empty() && !skip.wants(name)) {
            return false;
        }
        let wanted = entries.iter().filter(|entry| skip.wants(&entry.name)).cloned().collect();
        found.push((inside.to_owned(), dir.to_owned(), wanted));
        true
    })
    .await?;
    Ok(found)
}

async fn plan_uploads(remote: &mut Remote, items: Vec<Item>, into: String, skip: &Skip) -> Result<Vec<Trip>> {
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    let mut there = There::default();
    for item in items {
        let target = item.into.clone().unwrap_or_else(|| into.clone());
        if item.into.is_some() {
            there.make(remote, &target).await?;
        }
        let mut todo = vec![(PathBuf::from(&item.path), target, true)];
        while let Some((path, into, chosen)) = todo.pop() {
            let info = fs::metadata(&path).await?;
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let name = item.name.clone().filter(|_| chosen).unwrap_or(name);
            let target = join(&into, &name);
            if !info.is_dir() {
                files.push((path, target));
                continue;
            }
            there.make(remote, &target).await?;
            let mut children = fs::read_dir(&path).await?;
            while let Some(child) = children.next_entry().await? {
                // Links are not followed, they could loop.
                if !child.file_type().await?.is_symlink() && skip.wants(&child.file_name().to_string_lossy()) {
                    todo.push((child.path(), target.clone(), false));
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

async fn plan_relays(
    from: &mut Remote,
    to: &mut Remote,
    items: Vec<Item>,
    into: String,
    skip: &Skip,
) -> Result<Vec<Trip>> {
    let mut there = There::default();
    let mut trips = Vec::new();
    for item in items {
        let into = item.into.clone().unwrap_or_else(|| into.clone());
        let target = join(&into, base_name(&item.path));
        let mut files = Vec::new();
        if is_dir(from, &item).await? {
            for (inside, dir, entries) in tree(from, &item.path, skip).await? {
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
