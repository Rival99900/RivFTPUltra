//! One face for the FTP, SFTP and SCP clients.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use crate::error::{Error, Result};
use crate::ftp::{Ftp, within};
use crate::model::{Entry, Profile, Protocol, ServerInfo};
use crate::names::NameBook;
use crate::scp::Scp;
use crate::sftp::Sftp;

/// Receives every command (`out`) and answer (`in`).
pub type Log = Arc<dyn Fn(&str, &str) + Send + Sync>;

/// Fingerprints the user accepted, by `host:port`.
#[derive(Clone, Default)]
pub struct Trust(pub Arc<Mutex<HashMap<String, String>>>);

impl Trust {
    pub fn get(&self, address: &str) -> Option<String> {
        self.0.lock().unwrap().get(address).cloned()
    }

    pub fn set(&self, address: &str, fingerprint: &str) {
        self.0.lock().unwrap().insert(address.to_owned(), fingerprint.to_owned());
    }
}

/// A speed limit shared by every transfer.
#[derive(Default)]
pub struct Throttle {
    /// Bytes per second, 0 for no limit.
    pub limit: AtomicU64,
    next: Mutex<Option<Instant>>,
}

impl Throttle {
    /// Books the time that these bytes take at the chosen speed, and waits for it.
    async fn pace(&self, count: u64) {
        let limit = self.limit.load(Ordering::Relaxed);
        if limit == 0 {
            return;
        }
        let until = {
            let mut next = self.next.lock().unwrap();
            let start = next.map_or_else(Instant::now, |at| at.max(Instant::now()));
            let until = start + Duration::from_secs_f64(count as f64 / limit as f64);
            *next = Some(until);
            until
        };
        tokio::time::sleep_until(until.into()).await;
    }
}

/// Counts the bytes of a transfer and carries the order to stop.
#[derive(Clone, Default)]
pub struct Progress {
    pub done: Arc<AtomicU64>,
    pub cancel: CancellationToken,
    pub throttle: Arc<Throttle>,
    /// How long the file is, when it is known before it leaves.
    pub size: Option<u64>,
}

impl Progress {
    pub async fn add(&self, count: u64) {
        self.done.fetch_add(count, Ordering::Relaxed);
        self.throttle.pace(count).await;
    }
}

/// Moves bytes until the end of `from`. `abrupt_end` accepts a source that hangs up without
/// closing its encryption properly; the size check afterwards catches a cut file.
pub async fn copy<R, W>(from: &mut R, to: &mut W, progress: &Progress, idle: Duration, abrupt_end: bool) -> Result<()>
where
    R: AsyncRead + Unpin + ?Sized,
    W: AsyncWrite + Unpin + ?Sized,
{
    let mut chunk = vec![0; 128 * 1024];
    loop {
        let count = tokio::select! {
            () = progress.cancel.cancelled() => return Err(Error::cancelled()),
            read = within(idle, async { Ok(from.read(&mut chunk).await?) }) => match read {
                Ok(count) => count,
                Err(error) if abrupt_end && error.code == "connection_lost" => 0,
                Err(error) => return Err(error),
            }
        };
        if count == 0 {
            to.flush().await?;
            return Ok(());
        }
        tokio::select! {
            () = progress.cancel.cancelled() => return Err(Error::cancelled()),
            written = within(idle, async { Ok(to.write_all(&chunk[..count]).await?) }) => written?,
        }
        progress.add(count as u64).await;
    }
}

pub enum Remote {
    Ftp(Box<Ftp>),
    Sftp(Box<Sftp>),
    Scp(Box<Scp>),
}

macro_rules! any {
    ($self:expr, $client:ident => $call:expr) => {
        match $self {
            Remote::Ftp($client) => $call,
            Remote::Sftp($client) => $call,
            Remote::Scp($client) => $call,
        }
    };
}

impl Remote {
    pub async fn connect(
        profile: &Profile,
        password: &str,
        trust: &Trust,
        names: NameBook,
        log: Log,
        allow_plain: bool,
        jump: Option<&(Profile, String)>,
    ) -> Result<Self> {
        let scp = |names, log| async move {
            Ok(Self::Scp(Box::new(Scp::connect(profile, password, trust, names, log, jump).await?)))
        };
        let ssh = profile.protocol == Protocol::Sftp || (profile.protocol == Protocol::Auto && profile.port == 22);
        if profile.protocol == Protocol::Scp {
            scp(names, log).await
        } else if ssh {
            match Sftp::connect(profile, password, trust, names.clone(), log.clone(), jump).await {
                Ok(sftp) => Ok(Self::Sftp(Box::new(sftp))),
                // Routers and small devices often have SSH and nothing else.
                Err(error) if error.code == "no_sftp" => {
                    scp(names, log).await.map_err(|other: Error| if other.code == "no_shell" { error } else { other })
                }
                Err(error) => Err(error),
            }
        } else {
            let ftp = Ftp::connect(profile, password, trust, names, log, allow_plain).await?;
            Ok(Self::Ftp(Box::new(ftp)))
        }
    }

    pub fn home(&self) -> String {
        any!(self, client => client.home.clone())
    }

    pub fn info(&self) -> &ServerInfo {
        any!(self, client => &client.info)
    }

    pub async fn list(&mut self, dir: &str) -> Result<Vec<Entry>> {
        any!(self, client => client.list(dir).await)
    }

    pub async fn stat(&mut self, path: &str) -> Result<Option<Entry>> {
        any!(self, client => client.stat(path).await)
    }

    pub async fn make_dir(&mut self, path: &str) -> Result<()> {
        any!(self, client => client.make_dir(path).await)
    }

    pub async fn remove_file(&mut self, path: &str) -> Result<()> {
        any!(self, client => client.remove_file(path).await)
    }

    pub async fn remove_dir(&mut self, path: &str) -> Result<()> {
        any!(self, client => client.remove_dir(path).await)
    }

    pub async fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        any!(self, client => client.rename(from, to).await)
    }

    pub async fn chmod(&mut self, path: &str, mode: u32) -> Result<()> {
        any!(self, client => client.chmod(path, mode).await)
    }

    pub async fn set_time(&mut self, path: &str, at: i64) -> Result<()> {
        any!(self, client => client.set_time(path, at).await)
    }

    pub async fn keep_alive(&mut self) -> Result<()> {
        any!(self, client => client.keep_alive().await)
    }

    pub async fn download<W: AsyncWrite + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        sink: &mut W,
        progress: &Progress,
    ) -> Result<()> {
        any!(self, client => client.download(path, offset, sink, progress).await)
    }

    pub async fn upload<R: AsyncRead + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        source: &mut R,
        progress: &Progress,
    ) -> Result<()> {
        any!(self, client => client.upload(path, offset, source, progress).await)
    }

    /// Copies a file without bringing it here.
    pub async fn copy(&mut self, from: &str, to: &str) -> Result<()> {
        any!(self, client => client.copy(from, to).await)
    }

    /// Free and total space of the disk that holds this folder, when the server tells.
    pub async fn space(&mut self, dir: &str) -> Result<Option<(u64, Option<u64>)>> {
        any!(self, client => client.space(dir).await)
    }

    /// The SHA-256 of a file, computed by the server.
    pub async fn sha256(&mut self, path: &str) -> Result<Option<String>> {
        any!(self, client => client.sha256(path).await)
    }

    /// An FTP command, or a line for the shell of an SSH server.
    pub async fn raw(&mut self, dir: &str, line: &str) -> Result<serde_json::Value> {
        match self {
            Self::Ftp(client) => client.raw(line).await,
            Self::Sftp(client) => client.raw(dir, line).await,
            Self::Scp(client) => client.raw(dir, line).await,
        }
    }

    pub async fn quit(self) {
        any!(self, client => client.quit().await)
    }
}
