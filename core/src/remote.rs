//! One face for the FTP and SFTP clients.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use crate::error::{Error, Result};
use crate::ftp::{Ftp, within};
use crate::model::{Entry, Profile, Protocol, ServerInfo};
use crate::names::NameBook;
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

/// Counts the bytes of a transfer and carries the order to stop.
#[derive(Clone, Default)]
pub struct Progress {
    pub done: Arc<AtomicU64>,
    pub cancel: CancellationToken,
}

impl Progress {
    pub fn add(&self, count: u64) {
        self.done.fetch_add(count, Ordering::Relaxed);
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
        progress.add(count as u64);
    }
}

pub enum Remote {
    Ftp(Box<Ftp>),
    Sftp(Box<Sftp>),
}

macro_rules! both {
    ($self:expr, $client:ident => $call:expr) => {
        match $self {
            Remote::Ftp($client) => $call,
            Remote::Sftp($client) => $call,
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
    ) -> Result<Self> {
        let ssh = profile.protocol == Protocol::Sftp || (profile.protocol == Protocol::Auto && profile.port == 22);
        if ssh {
            let sftp = Sftp::connect(profile, password, trust, names, log).await?;
            Ok(Self::Sftp(Box::new(sftp)))
        } else {
            let ftp = Ftp::connect(profile, password, trust, names, log, allow_plain).await?;
            Ok(Self::Ftp(Box::new(ftp)))
        }
    }

    pub fn home(&self) -> String {
        both!(self, client => client.home.clone())
    }

    pub fn info(&self) -> &ServerInfo {
        both!(self, client => &client.info)
    }

    pub async fn list(&mut self, dir: &str) -> Result<Vec<Entry>> {
        both!(self, client => client.list(dir).await)
    }

    pub async fn stat(&mut self, path: &str) -> Result<Option<Entry>> {
        both!(self, client => client.stat(path).await)
    }

    pub async fn make_dir(&mut self, path: &str) -> Result<()> {
        both!(self, client => client.make_dir(path).await)
    }

    pub async fn remove_file(&mut self, path: &str) -> Result<()> {
        both!(self, client => client.remove_file(path).await)
    }

    pub async fn remove_dir(&mut self, path: &str) -> Result<()> {
        both!(self, client => client.remove_dir(path).await)
    }

    pub async fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        both!(self, client => client.rename(from, to).await)
    }

    pub async fn chmod(&mut self, path: &str, mode: u32) -> Result<()> {
        both!(self, client => client.chmod(path, mode).await)
    }

    pub async fn set_time(&mut self, path: &str, at: i64) -> Result<()> {
        both!(self, client => client.set_time(path, at).await)
    }

    pub async fn keep_alive(&mut self) -> Result<()> {
        both!(self, client => client.keep_alive().await)
    }

    pub async fn download<W: AsyncWrite + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        sink: &mut W,
        progress: &Progress,
    ) -> Result<()> {
        both!(self, client => client.download(path, offset, sink, progress).await)
    }

    pub async fn upload<R: AsyncRead + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        source: &mut R,
        progress: &Progress,
    ) -> Result<()> {
        both!(self, client => client.upload(path, offset, source, progress).await)
    }

    pub async fn raw(&mut self, line: &str) -> Result<serde_json::Value> {
        match self {
            Self::Ftp(client) => client.raw(line).await,
            Self::Sftp(_) => Err(Error::new("ftp_only", "")),
        }
    }

    pub async fn quit(self) {
        both!(self, client => client.quit().await)
    }
}
