//! A connected server: one connection to browse, a few more for the transfers.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as Lock};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use serde_json::{Value, json};
use tokio::sync::{Mutex, Semaphore};

use crate::api::Events;
use crate::error::{Error, Result};
use crate::model::{Entry, Kind, Profile, ServerInfo, join};
use crate::names::NameBook;
use crate::remote::{Log, Progress, Remote, Trust};

const NAP: Duration = Duration::from_secs(20);

pub struct Session {
    pub id: String,
    pub profile: Profile,
    password: String,
    allow_plain: bool,
    /// The server to go through, with its password.
    jump: Option<(Profile, String)>,
    trust: Trust,
    names: NameBook,
    log: Log,
    browse: Mutex<(Option<Remote>, Instant)>,
    idle: Lock<Vec<Remote>>,
    pub slots: Arc<Semaphore>,
    pub pictures: Semaphore,
    capacity: AtomicUsize,
    pub since: Instant,
    pub info: ServerInfo,
    pub home: String,
    /// Nothing can be changed on the server while this is on.
    pub read_only: AtomicBool,
}

impl Session {
    /// Opens the same server once more, without asking for the password again.
    pub async fn twin(&self, id: String, events: Events) -> Result<Arc<Self>> {
        let (profile, password, jump) = (self.profile.clone(), self.password.clone(), self.jump.clone());
        Self::open(id, profile, password, self.allow_plain, jump, self.trust.clone(), events).await
    }

    pub async fn open(
        id: String,
        profile: Profile,
        password: String,
        allow_plain: bool,
        jump: Option<(Profile, String)>,
        trust: Trust,
        events: Events,
    ) -> Result<Arc<Self>> {
        let names = NameBook::default();
        let log: Log = {
            let id = id.clone();
            Arc::new(move |way, text| {
                events("log", json!({ "session": id, "way": way, "text": text, "at": crate::time::now() }))
            })
        };
        let remote =
            Remote::connect(&profile, &password, &trust, names.clone(), log.clone(), allow_plain, jump.as_ref())
                .await?;
        let session = Arc::new(Self {
            id,
            home: remote.home(),
            info: remote.info().clone(),
            read_only: AtomicBool::new(profile.read_only),
            capacity: AtomicUsize::new(profile.parallel.clamp(1, 10)),
            pictures: Semaphore::new(2),
            slots: Arc::new(Semaphore::new(profile.parallel.clamp(1, 10))),
            profile,
            password,
            allow_plain,
            jump,
            trust,
            names,
            log,
            browse: Mutex::new((Some(remote), Instant::now())),
            since: Instant::now(),
            idle: Lock::default(),
        });
        session.clone().stay_awake();
        Ok(session)
    }

    /// Servers hang up on quiet visitors, so a word is said now and then.
    fn stay_awake(self: Arc<Self>) {
        let session = Arc::downgrade(&self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(40)).await;
                let Some(session) = session.upgrade() else { return };
                if let Ok(mut browse) = session.browse.try_lock()
                    && browse.1.elapsed() > NAP
                    && let Some(remote) = &mut browse.0
                {
                    if remote.keep_alive().await.is_err() {
                        browse.0 = None;
                    }
                    browse.1 = Instant::now();
                }
            }
        });
    }

    async fn dial(&self) -> Result<Remote> {
        let (names, log) = (self.names.clone(), self.log.clone());
        Remote::connect(&self.profile, &self.password, &self.trust, names, log, self.allow_plain, self.jump.as_ref())
            .await
    }

    /// Runs some work on the browsing connection, after making sure it is still alive.
    pub async fn run<T, F>(&self, work: F) -> Result<T>
    where
        F: for<'a> FnOnce(&'a mut Remote) -> BoxFuture<'a, Result<T>>,
    {
        let mut browse = self.browse.lock().await;
        if browse.1.elapsed() > NAP
            && let Some(remote) = &mut browse.0
            && remote.keep_alive().await.is_err()
        {
            browse.0 = None;
        }
        if browse.0.is_none() {
            browse.0 = Some(self.dial().await?);
        }
        let result = work(browse.0.as_mut().expect("connected just above")).await;
        if result.as_ref().is_err_and(Error::is_connection) {
            browse.0 = None;
        }
        browse.1 = Instant::now();
        result
    }

    pub async fn list(&self, dir: &str) -> Result<Vec<Entry>> {
        let once = || {
            let dir = dir.to_owned();
            self.run(move |remote| Box::pin(async move { remote.list(&dir).await }))
        };
        match once().await {
            Err(error) if error.is_connection() => once().await,
            other => other,
        }
    }

    /// A connection of its own, for long work that must not freeze the browsing.
    pub async fn borrow(&self) -> Result<Remote> {
        loop {
            let idle = self.idle.lock().unwrap().pop();
            match idle {
                Some(mut remote) => {
                    if remote.keep_alive().await.is_ok() {
                        return Ok(remote);
                    }
                }
                None => return self.dial().await,
            }
        }
    }

    /// Works with one connection less. False when only one is left.
    pub fn shrink(&self) -> bool {
        let less = |count: usize| (count > 1).then(|| count - 1);
        self.capacity.try_update(Ordering::Relaxed, Ordering::Relaxed, less).is_ok()
    }

    pub fn give_back(&self, remote: Remote) {
        let mut idle = self.idle.lock().unwrap();
        if idle.len() < self.capacity.load(Ordering::Relaxed) {
            idle.push(remote);
        }
    }

    pub async fn close(&self) {
        let idle: Vec<_> = self.idle.lock().unwrap().drain(..).collect();
        for remote in idle {
            remote.quit().await;
        }
        if let Some(remote) = self.browse.lock().await.0.take() {
            remote.quit().await;
        }
    }

    pub fn describe(&self) -> Value {
        json!({ "id": self.id, "profile": self.profile, "home": self.home, "info": self.info,
            "readOnly": self.read_only.load(Ordering::Relaxed) })
    }
}

/// Visits a folder and everything under it, hidden items included. Links are reported but not
/// followed, so a loop cannot trap the walk. `see` returns false to skip a folder.
pub async fn walk(
    remote: &mut Remote,
    root: &str,
    progress: &Progress,
    mut see: impl FnMut(&str, &[Entry]) -> bool,
) -> Result<Vec<(String, Error)>> {
    let mut closed = Vec::new();
    let mut todo = vec![root.to_owned()];
    while let Some(dir) = todo.pop() {
        if progress.cancel.is_cancelled() {
            return Err(Error::cancelled());
        }
        match remote.list(&dir).await {
            Ok(entries) => {
                if see(&dir, &entries) {
                    let folders = entries.iter().filter(|entry| entry.kind == Kind::Dir);
                    todo.extend(folders.map(|entry| join(&dir, &entry.name)));
                }
            }
            Err(error) if error.is_connection() || dir == root => return Err(error),
            Err(error) => closed.push((dir, error)),
        }
    }
    Ok(closed)
}
