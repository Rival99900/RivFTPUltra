//! SFTP over SSH. Reads and writes are sent in batches, otherwise each block would wait for
//! the previous one and a distant server would feel ten times slower.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::stream::{FuturesOrdered, StreamExt};
use russh::ChannelMsg;
use russh::client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, load_secret_key};
use russh_sftp::client::RawSftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::{FileAttributes, FileType, OpenFlags, Packet, StatusCode};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::{Error, Result, system_words};
use crate::ftp::within;
use crate::model::{Entry, Kind, Profile, ServerInfo, base_name};
use crate::names::NameBook;
use crate::remote::{Log, Progress, Trust};

const BLOCK: usize = 32 * 1024;
const IN_FLIGHT: usize = 64;
const CONNECT: Duration = Duration::from_secs(20);

pub struct Keys {
    trusted: Option<String>,
    seen: Arc<Mutex<Value>>,
}

impl client::Handler for Keys {
    type Error = russh::Error;

    async fn check_server_key(&mut self, server: &PublicKeyOrCertificate) -> std::result::Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = server else { return Ok(false) };
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        let known = self.trusted.as_deref() == Some(fingerprint.as_str());
        *self.seen.lock().unwrap() = json!({ "fingerprint": fingerprint, "keyType": key.algorithm().to_string() });
        Ok(known)
    }
}

pub struct Sftp {
    ssh: Handle<Keys>,
    /// The server in between, kept connected as long as this one.
    _jump: Option<Handle<Keys>>,
    extensions: Vec<String>,
    sftp: RawSftpSession,
    pub info: ServerInfo,
    pub home: String,
    names: NameBook,
    log: Log,
}

fn broken(error: &SftpError) -> Error {
    let text = error.to_string();
    let code = match error {
        SftpError::Status(status) => match status.status_code {
            StatusCode::NoSuchFile => "not_found",
            StatusCode::PermissionDenied => "denied",
            StatusCode::OpUnsupported => "unsupported",
            StatusCode::NoConnection | StatusCode::ConnectionLost => "connection_lost",
            _ => {
                return Error {
                    code: Error::from_reply(550, &status.error_message).code,
                    ..Error::new("server", &status.error_message)
                };
            }
        },
        SftpError::Timeout => "timeout",
        _ => "connection_lost",
    };
    Error::new(code, text)
}

impl From<SftpError> for Error {
    fn from(error: SftpError) -> Self {
        broken(&error)
    }
}

pub fn ssh_error(error: &russh::Error) -> Error {
    match error {
        russh::Error::IO(io) => Error { message: system_words(io), ..Error::from(std::io::Error::from(io.kind())) },
        russh::Error::ConnectionTimeout => Error::new("timeout", ""),
        other => Error::new("ssh", other.to_string()),
    }
}

impl Sftp {
    pub async fn connect(
        profile: &Profile,
        password: &str,
        trust: &Trust,
        names: NameBook,
        log: Log,
        jump: Option<&(Profile, String)>,
    ) -> Result<Self> {
        let through = match jump {
            Some((gate, secret)) => Some(open_ssh(gate, secret, trust, &log, None).await?.0),
            None => None,
        };
        let (ssh, key_type) = open_ssh(profile, password, trust, &log, through.as_ref()).await?;

        let mut channel = ssh.channel_open_session().await.map_err(|error| ssh_error(&error))?;
        channel.request_subsystem(true, "sftp").await.map_err(|_| Error::new("no_sftp", ""))?;
        // A server without SFTP says so at once: there is no need to wait for a silence.
        within(Duration::from_secs(30), async {
            loop {
                match channel.wait().await {
                    Some(ChannelMsg::Success) => return Ok(()),
                    Some(ChannelMsg::Failure | ChannelMsg::Close | ChannelMsg::Eof) | None => {
                        return Err(Error::new("no_sftp", ""));
                    }
                    Some(_) => {}
                }
            }
        })
        .await?;
        let sftp = RawSftpSession::new(channel.into_stream());
        sftp.set_timeout(45);
        let hello = sftp.init().await.map_err(|_| Error::new("no_sftp", ""))?;
        let extensions: Vec<String> = hello.extensions.into_keys().collect();
        let home = sftp.realpath(".").await?;
        let home = home.files.first().map_or_else(|| "/".into(), |file| names.decode(file.filename.as_bytes()));

        let info = ServerInfo {
            protocol: "SFTP".into(),
            encryption: format!("SSH ({key_type})"),
            can_resume: true,
            can_chmod: true,
            can_set_time: true,
            can_copy: extensions.iter().any(|name| name == "copy-data"),
            can_hash: true,
            features: extensions.clone(),
            ..Default::default()
        };
        Ok(Self { ssh, _jump: through, extensions, sftp, info, home, names, log })
    }

    fn path(&self, path: &str) -> Result<Vec<u8>> {
        self.names.encode(path)
    }

    fn note(&self, action: &str, path: &str) {
        (self.log)("out", &format!("{action} {path}"));
    }

    pub async fn list(&mut self, dir: &str) -> Result<Vec<Entry>> {
        self.note("ls -a", dir);
        let handle = self.sftp.opendir(self.path(dir)?).await?.handle;
        let mut out = Vec::new();
        loop {
            match self.sftp.readdir(handle.clone()).await {
                Ok(batch) => {
                    for file in batch.files {
                        let name = self.names.decode(file.filename.as_bytes());
                        if name != "." && name != ".." {
                            let mut entry = entry(name, &file.attrs);
                            let mut words = file.longname.split_whitespace().skip(2);
                            entry.owner = words.next().map(str::to_owned).or(entry.owner);
                            entry.group = words.next().map(str::to_owned).or(entry.group);
                            out.push(entry);
                        }
                    }
                }
                Err(SftpError::Status(status)) if status.status_code == StatusCode::Eof => break,
                Err(error) => {
                    let _ = self.sftp.close(handle).await;
                    return Err(error.into());
                }
            }
        }
        self.sftp.close(handle).await?;
        for link in out.iter_mut().filter(|entry| entry.kind == Kind::Link) {
            let path = self.path(&crate::model::join(dir, &link.name))?;
            if let Ok(target) = self.sftp.readlink(path).await {
                link.target = target.files.first().map(|file| self.names.decode(file.filename.as_bytes()));
            }
        }
        (self.log)("in", &format!("{} items", out.len()));
        Ok(out)
    }

    pub async fn stat(&mut self, path: &str) -> Result<Option<Entry>> {
        match self.sftp.stat(self.path(path)?).await {
            Ok(found) => Ok(Some(entry(base_name(path).to_owned(), &found.attrs))),
            Err(SftpError::Status(status)) if status.status_code == StatusCode::NoSuchFile => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn make_dir(&mut self, path: &str) -> Result<()> {
        self.note("mkdir", path);
        self.sftp.mkdir(self.path(path)?, FileAttributes::empty()).await?;
        Ok(())
    }

    pub async fn remove_file(&mut self, path: &str) -> Result<()> {
        self.note("rm", path);
        self.sftp.remove(self.path(path)?).await?;
        Ok(())
    }

    pub async fn remove_dir(&mut self, path: &str) -> Result<()> {
        self.note("rmdir", path);
        self.sftp.rmdir(self.path(path)?).await?;
        Ok(())
    }

    pub async fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        self.note("rename", &format!("{from} -> {to}"));
        self.sftp.rename(self.path(from)?, self.path(to)?).await?;
        Ok(())
    }

    pub async fn chmod(&mut self, path: &str, mode: u32) -> Result<()> {
        self.note(&format!("chmod {mode:03o}"), path);
        let mut attrs = FileAttributes::empty();
        attrs.permissions = Some(mode);
        self.sftp.setstat(self.path(path)?, attrs).await?;
        Ok(())
    }

    pub async fn set_time(&mut self, path: &str, at: i64) -> Result<()> {
        let Ok(at) = u32::try_from(at) else { return Ok(()) };
        let mut attrs = FileAttributes::empty();
        attrs.atime = Some(at);
        attrs.mtime = Some(at);
        self.sftp.setstat(self.path(path)?, attrs).await?;
        Ok(())
    }

    pub async fn copy(&mut self, from: &str, to: &str) -> Result<()> {
        if !self.info.can_copy {
            return Err(Error::new("unsupported", ""));
        }
        self.note("copy", &format!("{from} -> {to}"));
        let source = self.sftp.open(self.path(from)?, OpenFlags::READ, FileAttributes::empty()).await?.handle;
        let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
        let target = match self.sftp.open(self.path(to)?, flags, FileAttributes::empty()).await {
            Ok(target) => target.handle,
            Err(error) => {
                let _ = self.sftp.close(source).await;
                return Err(error.into());
            }
        };
        // Handle, offset and length of the source (0 means everything), then handle and offset of the copy.
        let mut data = Vec::new();
        put(&mut data, source.as_bytes());
        data.extend_from_slice(&[0; 16]);
        put(&mut data, target.as_bytes());
        data.extend_from_slice(&[0; 8]);
        let done = self.sftp.extended("copy-data", data).await;
        let _ = self.sftp.close(source).await;
        self.sftp.close(target).await?;
        match done? {
            Packet::Status(status) if status.status_code != StatusCode::Ok => Err(SftpError::Status(status).into()),
            _ => Ok(()),
        }
    }

    pub async fn space(&mut self, dir: &str) -> Result<Option<(u64, Option<u64>)>> {
        if !self.extensions.iter().any(|name| name == "statvfs@openssh.com") {
            return Ok(None);
        }
        let mut data = Vec::new();
        put(&mut data, &self.path(dir)?);
        let Packet::ExtendedReply(reply) = self.sftp.extended("statvfs@openssh.com", data).await? else {
            return Ok(None);
        };
        // Eleven numbers: block size, fragment size, blocks, free blocks, blocks free for everyone...
        let numbers: Vec<u64> = reply.data.as_chunks::<8>().0.iter().map(|bytes| u64::from_be_bytes(*bytes)).collect();
        let [_, unit, total, _, free, ..] = numbers[..] else { return Ok(None) };
        Ok(Some((free * unit, Some(total * unit))))
    }

    /// SFTP has no checksum, but most SSH servers can run `sha256sum`.
    pub async fn sha256(&mut self, path: &str) -> Result<Option<String>> {
        let mut line = b"sha256sum -- ".to_vec();
        line.extend(quote(&self.path(path)?));
        let Ok(done) = exec(&self.ssh, line, Duration::from_secs(300)).await else { return Ok(None) };
        // A name with special characters puts a backslash in front of the hash.
        let text = String::from_utf8_lossy(&done.out).trim_start_matches('\\').to_owned();
        let hash = text.split_whitespace().next().unwrap_or("").to_lowercase();
        Ok((hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash))
    }

    pub async fn raw(&mut self, dir: &str, line: &str) -> Result<Value> {
        (self.log)("out", &format!("$ {line}"));
        type_in(&self.ssh, &self.path(dir)?, line).await
    }

    pub async fn keep_alive(&mut self) -> Result<()> {
        if self.ssh.is_closed() { Err(Error::new("connection_lost", "")) } else { Ok(()) }
    }

    pub async fn quit(self) {
        let _ = self.ssh.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    }

    pub async fn download<W: AsyncWrite + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        sink: &mut W,
        progress: &Progress,
    ) -> Result<()> {
        self.note("get", path);
        let handle = self.sftp.open(self.path(path)?, OpenFlags::READ, FileAttributes::empty()).await?.handle;
        let read = async {
            let mut next = offset;
            let mut waiting = FuturesOrdered::new();
            loop {
                while waiting.len() < IN_FLIGHT {
                    let (sftp, handle, at) = (&self.sftp, handle.clone(), next);
                    waiting.push_back(async move { (at, sftp.read(handle, at, BLOCK as u32).await) });
                    next += BLOCK as u64;
                }
                let answer = tokio::select! {
                    () = progress.cancel.cancelled() => return Err(Error::cancelled()),
                    answer = waiting.next() => answer.expect("the window is never empty"),
                };
                match answer {
                    (at, Ok(block)) => {
                        let count = block.data.len();
                        sink.write_all(&block.data).await?;
                        progress.add(count as u64).await;
                        if count < BLOCK {
                            // A short block: restart right after it, the end of file will follow.
                            waiting = FuturesOrdered::new();
                            next = at + count as u64;
                        }
                    }
                    (_, Err(SftpError::Status(status))) if status.status_code == StatusCode::Eof => {
                        sink.flush().await?;
                        return Ok(());
                    }
                    (_, Err(error)) => return Err(error.into()),
                }
            }
        };
        let result = read.await;
        let _ = self.sftp.close(handle).await;
        result
    }

    pub async fn upload<R: AsyncRead + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        source: &mut R,
        progress: &Progress,
    ) -> Result<()> {
        self.note("put", path);
        let mut flags = OpenFlags::WRITE | OpenFlags::CREATE;
        if offset == 0 {
            flags |= OpenFlags::TRUNCATE;
        }
        let handle = self.sftp.open(self.path(path)?, flags, FileAttributes::empty()).await?.handle;
        let write = async {
            let mut at = offset;
            let mut waiting = VecDeque::new();
            let mut block = vec![0; BLOCK];
            loop {
                let mut filled = 0;
                while filled < BLOCK {
                    let count = source.read(&mut block[filled..]).await?;
                    if count == 0 {
                        break;
                    }
                    filled += count;
                }
                if filled > 0 {
                    waiting.push_back((filled, self.sftp.write_nowait(handle.as_bytes(), at, &block[..filled])?));
                    at += filled as u64;
                }
                while waiting.len() >= IN_FLIGHT || (filled < BLOCK && !waiting.is_empty()) {
                    let (count, pending) = waiting.pop_front().expect("checked just above");
                    tokio::select! {
                        () = progress.cancel.cancelled() => return Err(Error::cancelled()),
                        done = pending => { done?; }
                    }
                    progress.add(count as u64).await;
                }
                if filled < BLOCK {
                    return Ok(());
                }
            }
        };
        let result = write.await;
        let closed = self.sftp.close(handle).await;
        result?;
        closed?;
        Ok(())
    }
}

fn entry(name: String, attrs: &FileAttributes) -> Entry {
    let kind = match attrs.file_type() {
        FileType::Dir => Kind::Dir,
        FileType::Symlink => Kind::Link,
        _ => Kind::File,
    };
    let mut entry = Entry::new(name, kind);
    entry.size = if kind == Kind::Dir { 0 } else { attrs.size.unwrap_or(0) };
    entry.mtime = attrs.mtime.map(i64::from);
    entry.precise = entry.mtime.is_some();
    entry.mode = attrs.permissions.map(|mode| mode & 0o7777);
    entry.owner = attrs.uid.map(|id| id.to_string());
    entry.group = attrs.gid.map(|id| id.to_string());
    entry
}

/// What a command of the server answered.
pub struct Done {
    pub code: u32,
    pub out: Vec<u8>,
    pub err: String,
}

/// Runs one command on the server.
pub async fn exec(ssh: &Handle<Keys>, line: Vec<u8>, limit: Duration) -> Result<Done> {
    let mut channel = ssh.channel_open_session().await.map_err(|error| ssh_error(&error))?;
    channel.exec(true, line).await.map_err(|_| Error::new("no_shell", ""))?;
    let _ = channel.eof().await;
    let (mut done, mut err) = (Done { code: 0, out: Vec::new(), err: String::new() }, Vec::new());
    within(limit, async {
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } => done.out.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, .. } => err.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => done.code = exit_status,
                ChannelMsg::Failure => return Err(Error::new("no_shell", "")),
                _ => {}
            }
        }
        Ok(())
    })
    .await?;
    done.err = String::from_utf8_lossy(&err).trim().to_owned();
    Ok(done)
}

/// A command typed by the person, in the folder that is open.
pub async fn type_in(ssh: &Handle<Keys>, dir: &[u8], line: &str) -> Result<Value> {
    let mut full = b"cd ".to_vec();
    full.extend(quote(dir));
    full.extend_from_slice(b" 2>/dev/null; ");
    full.extend_from_slice(line.as_bytes());
    let done = exec(ssh, full, Duration::from_secs(120)).await?;
    let mut text = String::from_utf8_lossy(&done.out).trim_end().to_owned();
    if !done.err.is_empty() {
        text = format!("{text}\n{}", done.err).trim_start().to_owned();
    }
    Ok(json!({ "code": done.code, "text": text }))
}

/// Makes a name safe for a command line: nothing in it means anything any more.
pub fn quote(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![b'\''];
    for &byte in bytes {
        // A quote is closed, escaped, and opened again.
        if byte == b'\'' { out.extend_from_slice(b"'\\''") } else { out.push(byte) }
    }
    out.push(b'\'');
    out
}

/// A length, then the bytes: the way SSH writes text.
fn put(data: &mut Vec<u8>, bytes: &[u8]) {
    data.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    data.extend_from_slice(bytes);
}

/// Connects and logs in, directly or through another server. Also returns the type of the key.
pub async fn open_ssh(
    profile: &Profile,
    password: &str,
    trust: &Trust,
    log: &Log,
    through: Option<&Handle<Keys>>,
) -> Result<(Handle<Keys>, String)> {
    let mut config = client::Config::default();
    config.keepalive_interval = Some(Duration::from_secs(30));
    config.nodelay = true;
    let config = Arc::new(config);
    let trusted = trust.get(&profile.address());
    let seen = Arc::new(Mutex::new(Value::Null));
    let handler = Keys { trusted: trusted.clone(), seen: seen.clone() };
    log("info", &format!("SSH {}", profile.address()));
    let mut ssh = within(CONNECT, async {
        let connected = match through {
            Some(gate) => {
                let (host, port) = (profile.host.clone(), u32::from(profile.port()));
                let tunnel = gate
                    .channel_open_direct_tcpip(host, port, "127.0.0.1", 0)
                    .await
                    .map_err(|error| Error::new("jump_refused", error.to_string()))?;
                client::connect_stream(config, tunnel.into_stream(), handler).await
            }
            None => client::connect(config, (profile.host.as_str(), profile.port()), handler).await,
        };
        connected.map_err(|error| match error {
            russh::Error::UnknownKey => {
                let code = if trusted.is_some() { "host_changed" } else { "host_unknown" };
                let mut detail = seen.lock().unwrap().clone();
                // With two servers in a row, the question must name the right one.
                detail["address"] = profile.address().into();
                Error::new(code, "").with(detail)
            }
            other => {
                let mut error = ssh_error(&other);
                if error.message.contains("lookup") {
                    error.code = "bad_host";
                }
                error
            }
        })
    })
    .await?;
    authenticate(&mut ssh, profile, password).await?;
    log("info", "SSH login accepted");
    let key_type = seen.lock().unwrap()["keyType"].as_str().unwrap_or("").to_owned();
    Ok((ssh, key_type))
}

/// Tries every key of the SSH agent: the one of the system, or Pageant on Windows.
async fn ask_agent(ssh: &mut Handle<Keys>, user: &str) -> Result<()> {
    use russh::keys::agent::{AgentIdentity, client::AgentClient};
    let none = |error: russh::keys::Error| Error::new("no_agent", error.to_string());
    #[cfg(unix)]
    let mut agent = AgentClient::connect_env().await.map_err(none)?.dynamic();
    #[cfg(windows)]
    let mut agent = match AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent").await {
        Ok(agent) => agent.dynamic(),
        Err(_) => AgentClient::connect_pageant().await.map_err(none)?.dynamic(),
    };
    let hash = ssh.best_supported_rsa_hash().await.map_err(|error| ssh_error(&error))?.flatten();
    for identity in agent.request_identities().await.map_err(none)? {
        let AgentIdentity::PublicKey { key, .. } = identity else { continue };
        if let Ok(AuthResult::Success) = ssh.authenticate_publickey_with(user, key, hash, &mut agent).await {
            return Ok(());
        }
    }
    Err(Error::new("key_refused", ""))
}

async fn authenticate(ssh: &mut Handle<Keys>, profile: &Profile, password: &str) -> Result<()> {
    let user = profile.user.as_str();
    let fail = |error: russh::Error| ssh_error(&error);
    if profile.key_file == "@agent" {
        return ask_agent(ssh, user).await;
    }
    if !profile.key_file.is_empty() {
        let secret = (!password.is_empty()).then_some(password);
        let key = load_secret_key(Path::new(&profile.key_file), secret).map_err(|error| {
            use russh::keys::Error as Key;
            match error {
                Key::KeyIsEncrypted if secret.is_none() => Error::new("key_locked", ""),
                Key::IO(io) => Error::new("key_missing", io.to_string()),
                other if secret.is_some() => Error::new("key_locked", other.to_string()),
                other => Error::new("key_bad", other.to_string()),
            }
        })?;
        let hash = ssh.best_supported_rsa_hash().await.map_err(fail)?.flatten();
        let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
        return match ssh.authenticate_publickey(user, key).await.map_err(fail)? {
            AuthResult::Success => Ok(()),
            AuthResult::Failure { .. } => Err(Error::new("key_refused", "")),
        };
    }
    if matches!(ssh.authenticate_password(user, password).await.map_err(fail)?, AuthResult::Success) {
        return Ok(());
    }
    // Some servers ask the password as a question instead.
    let mut answer = ssh.authenticate_keyboard_interactive_start(user, None).await.map_err(fail)?;
    for _ in 0..4 {
        match answer {
            KeyboardInteractiveAuthResponse::Success => return Ok(()),
            KeyboardInteractiveAuthResponse::Failure { .. } => break,
            KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                let replies = prompts.iter().map(|_| password.to_owned()).collect();
                answer = ssh.authenticate_keyboard_interactive_respond(replies).await.map_err(fail)?;
            }
        }
    }
    Err(Error::new("login", ""))
}
