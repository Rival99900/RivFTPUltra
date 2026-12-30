//! SCP: files over SSH for the servers that have no SFTP, such as many routers and small devices.
//! Whole files travel with the `scp` of the server. Folders, names and rights go through its usual
//! commands, which every Unix understands the same way, BusyBox included.

use std::time::Duration;

use russh::ChannelMsg;
use russh::client::Handle;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::{Error, Result};
use crate::ftp::within;
use crate::listing;
use crate::model::{Entry, Profile, ServerInfo, base_name};
use crate::names::NameBook;
use crate::remote::{Log, Progress, Trust, copy};
use crate::sftp::{Done, Keys, exec, open_ssh, quote, ssh_error, type_in};
use crate::time;

const ANSWER: Duration = Duration::from_secs(45);
const DATA: Duration = Duration::from_secs(60);

pub struct Scp {
    ssh: Handle<Keys>,
    _jump: Option<Handle<Keys>>,
    /// The server has the `scp` program. Without it, `cat` does the same work.
    has_scp: bool,
    pub info: ServerInfo,
    pub home: String,
    names: NameBook,
    log: Log,
}

/// The words of the commands, as a clear code.
fn refused(done: &Done) -> Error {
    // A shell can complain about its language first.
    let text = done.err.lines().last().unwrap_or_default();
    match done.code {
        127 => Error::new("unsupported", text),
        _ => Error::from_reply(550, text),
    }
}

impl Scp {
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
        // Some accounts greet people with a text: the answer is what follows the mark.
        let hello =
            exec(&ssh, b"echo; echo rivftp; pwd; command -v scp; command -v sha256sum".to_vec(), ANSWER).await?;
        let mut lines = hello.out.split(|&byte| byte == b'\n').skip_while(|line| *line != b"rivftp").skip(1);
        let home =
            lines.next().filter(|line| line.starts_with(b"/")).ok_or_else(|| Error::new("no_shell", hello.err))?;
        let home = names.decode(home);
        let tools: Vec<_> = lines.map(|line| String::from_utf8_lossy(line).into_owned()).collect();
        let has = |name: &str| tools.iter().any(|tool| tool.ends_with(name));
        let info = ServerInfo {
            protocol: "SCP".into(),
            encryption: format!("SSH ({key_type})"),
            can_resume: true,
            can_chmod: true,
            can_set_time: true,
            can_copy: true,
            can_hash: has("sha256sum"),
            features: tools.iter().filter(|tool| !tool.is_empty()).cloned().collect(),
            ..Default::default()
        };
        Ok(Self { has_scp: has("scp"), ssh, _jump: through, info, home, names, log })
    }

    /// Runs `verb` on these paths, and gives what it wrote.
    async fn run(&mut self, verb: &str, paths: &[&str]) -> Result<Done> {
        (self.log)("out", &format!("{verb} {}", paths.join(" ")));
        // The same words and the same clock everywhere. Without UTF-8, small systems hide accents.
        let mut line = format!("LC_ALL=C.UTF-8 TZ=UTC0 {verb} --").into_bytes();
        for path in paths {
            line.push(b' ');
            line.extend(quote(&self.names.encode(path)?));
        }
        exec(&self.ssh, line, ANSWER).await
    }

    async fn must(&mut self, verb: &str, paths: &[&str]) -> Result<Vec<u8>> {
        let done = self.run(verb, paths).await?;
        if done.code == 0 { Ok(done.out) } else { Err(refused(&done)) }
    }

    pub async fn list(&mut self, dir: &str) -> Result<Vec<Entry>> {
        // The slash at the end enters a folder that is behind a link.
        let inside = format!("{}/", dir.trim_end_matches('/'));
        let done = self.run("ls -la", &[&inside]).await?;
        // One item that cannot be read makes `ls` complain, and the others are still there.
        if done.code != 0 && done.out.is_empty() {
            return Err(refused(&done));
        }
        let found = listing::parse_list(&done.out, &self.names, time::now());
        (self.log)("in", &format!("{} items", found.len()));
        Ok(found)
    }

    pub async fn stat(&mut self, path: &str) -> Result<Option<Entry>> {
        let done = self.run("ls -ladL", &[path]).await?;
        if done.code != 0 {
            let error = refused(&done);
            return if error.code == "not_found" { Ok(None) } else { Err(error) };
        }
        let found = listing::parse_list(&done.out, &self.names, time::now()).into_iter().next();
        Ok(found.map(|entry| Entry { hidden: None, name: base_name(path).to_owned(), ..entry }))
    }

    pub async fn make_dir(&mut self, path: &str) -> Result<()> {
        self.must("mkdir", &[path]).await.map(|_| ())
    }

    pub async fn remove_file(&mut self, path: &str) -> Result<()> {
        // Without `-f` it would ask a question to nobody. It also says nothing of a missing file.
        self.must("rm -f", &[path]).await.map(|_| ())
    }

    pub async fn remove_dir(&mut self, path: &str) -> Result<()> {
        self.must("rmdir", &[path]).await.map(|_| ())
    }

    pub async fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        self.must("mv -f", &[from, to]).await.map(|_| ())
    }

    pub async fn chmod(&mut self, path: &str, mode: u32) -> Result<()> {
        self.must(&format!("chmod {mode:03o}"), &[path]).await.map(|_| ())
    }

    pub async fn set_time(&mut self, path: &str, at: i64) -> Result<()> {
        let stamp = time::format_ftp(at);
        let (Some(minutes), Some(seconds)) = (stamp.get(..12), stamp.get(12..14)) else { return Ok(()) };
        self.must(&format!("touch -t {minutes}.{seconds}"), &[path]).await.map(|_| ())
    }

    pub async fn copy(&mut self, from: &str, to: &str) -> Result<()> {
        self.must("cp -p", &[from, to]).await.map(|_| ())
    }

    pub async fn space(&mut self, dir: &str) -> Result<Option<(u64, Option<u64>)>> {
        let Ok(out) = self.must("df -Pk", &[dir]).await else { return Ok(None) };
        let text = String::from_utf8_lossy(&out);
        // Name of the disk, size, used, free.
        let numbers = text.lines().last().map(|line| line.split_whitespace().skip(1).map(str::parse::<u64>));
        let numbers: Vec<u64> = numbers.into_iter().flatten().take(3).filter_map(|number| number.ok()).collect();
        let [total, _, free] = numbers[..] else { return Ok(None) };
        Ok(Some((free * 1024, Some(total * 1024))))
    }

    pub async fn sha256(&mut self, path: &str) -> Result<Option<String>> {
        if !self.info.can_hash {
            return Ok(None);
        }
        let mut line = b"sha256sum -- ".to_vec();
        line.extend(quote(&self.names.encode(path)?));
        let done = exec(&self.ssh, line, Duration::from_secs(300)).await?;
        let text = String::from_utf8_lossy(&done.out).trim_start_matches('\\').to_owned();
        let hash = text.split_whitespace().next().unwrap_or("").to_lowercase();
        Ok((hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash))
    }

    pub async fn raw(&mut self, dir: &str, line: &str) -> Result<serde_json::Value> {
        (self.log)("out", &format!("$ {line}"));
        type_in(&self.ssh, &self.names.encode(dir)?, line).await
    }

    pub async fn keep_alive(&mut self) -> Result<()> {
        if self.ssh.is_closed() { Err(Error::new("connection_lost", "")) } else { Ok(()) }
    }

    pub async fn quit(self) {
        let _ = self.ssh.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    }

    // ---------------------------------------------------------------- files

    pub async fn download<W: AsyncWrite + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        sink: &mut W,
        progress: &Progress,
    ) -> Result<()> {
        let name = quote(&self.names.encode(path)?);
        if offset == 0 && self.has_scp {
            (self.log)("out", &format!("scp -f {path}"));
            let mut line = b"scp -f -- ".to_vec();
            line.extend(name);
            return self.take(line, sink, progress).await;
        }
        (self.log)("out", &format!("cat {path}"));
        let mut line =
            if offset == 0 { b"cat -- ".to_vec() } else { format!("tail -c +{} -- ", offset + 1).into_bytes() };
        line.extend(name);
        let mut channel = self.ssh.channel_open_session().await.map_err(|error| ssh_error(&error))?;
        channel.exec(true, line).await.map_err(|error| ssh_error(&error))?;
        let mut done = Done { code: 0, out: Vec::new(), err: String::new() };
        loop {
            let message = tokio::select! {
                () = progress.cancel.cancelled() => return Err(Error::cancelled()),
                message = within(DATA, async { Ok(channel.wait().await) }) => message?,
            };
            match message {
                Some(ChannelMsg::Data { data }) => {
                    sink.write_all(&data).await?;
                    progress.add(data.len() as u64).await;
                }
                Some(ChannelMsg::ExtendedData { data, .. }) => done.err += &String::from_utf8_lossy(&data),
                Some(ChannelMsg::ExitStatus { exit_status }) => done.code = exit_status,
                Some(_) => {}
                None => break,
            }
        }
        sink.flush().await?;
        if done.code == 0 { Ok(()) } else { Err(refused(&done)) }
    }

    /// The server speaks first in this old protocol: a line with the rights, the size and the name,
    /// then the bytes, then a zero. Each step waits for a zero in return.
    async fn take<W: AsyncWrite + Unpin>(&mut self, line: Vec<u8>, sink: &mut W, progress: &Progress) -> Result<()> {
        let channel = self.ssh.channel_open_session().await.map_err(|error| ssh_error(&error))?;
        channel.exec(true, line).await.map_err(|error| ssh_error(&error))?;
        let mut stream = channel.into_stream();
        stream.write_all(&[0]).await?;
        stream.flush().await?;
        let head = agreed(&mut stream).await?;
        let size: u64 = head
            .split(|&byte| byte == b' ')
            .nth(1)
            .and_then(|size| std::str::from_utf8(size).ok()?.parse().ok())
            .ok_or_else(|| Error::new("server", String::from_utf8_lossy(&head)))?;
        stream.write_all(&[0]).await?;
        stream.flush().await?;
        let mut body = (&mut stream).take(size);
        copy(&mut body, sink, progress, DATA, false).await?;
        if body.limit() > 0 {
            return Err(Error::new("connection_lost", ""));
        }
        agreed(&mut stream).await?;
        stream.write_all(&[0]).await?;
        stream.shutdown().await.ok();
        Ok(())
    }

    pub async fn upload<R: AsyncRead + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        source: &mut R,
        progress: &Progress,
    ) -> Result<()> {
        let name = quote(&self.names.encode(path)?);
        if let (0, true, Some(size)) = (offset, self.has_scp, progress.size) {
            (self.log)("out", &format!("scp -t {path}"));
            let mut line = b"scp -t -- ".to_vec();
            line.extend(name);
            let channel = self.ssh.channel_open_session().await.map_err(|error| ssh_error(&error))?;
            channel.exec(true, line).await.map_err(|error| ssh_error(&error))?;
            let mut stream = channel.into_stream();
            agreed(&mut stream).await?;
            // The name in this line is not used: the command already has the full path. The rights are
            // the widest ones, from which the server takes away what its own settings forbid.
            stream.write_all(format!("C0666 {size} file\n").as_bytes()).await?;
            stream.flush().await?;
            agreed(&mut stream).await?;
            let mut body = source.take(size);
            copy(&mut body, &mut stream, progress, DATA, false).await?;
            if body.limit() > 0 {
                return Err(Error::new("size_mismatch", ""));
            }
            stream.write_all(&[0]).await?;
            stream.flush().await?;
            agreed(&mut stream).await?;
            stream.shutdown().await.ok();
            return Ok(());
        }
        (self.log)("out", &format!("cat > {path}"));
        let mut line = if offset == 0 { b"cat > ".to_vec() } else { b"cat >> ".to_vec() };
        line.extend(name);
        let mut channel = self.ssh.channel_open_session().await.map_err(|error| ssh_error(&error))?;
        channel.exec(true, line).await.map_err(|error| ssh_error(&error))?;
        let mut writer = channel.make_writer();
        let sent = copy(source, &mut writer, progress, DATA, false).await;
        drop(writer);
        if matches!(&sent, Err(error) if error.code == "cancelled") {
            return sent;
        }
        let _ = channel.eof().await;
        let mut done = Done { code: 0, out: Vec::new(), err: String::new() };
        within(DATA, async {
            while let Some(message) = channel.wait().await {
                match message {
                    ChannelMsg::ExtendedData { data, .. } => done.err += &String::from_utf8_lossy(&data),
                    ChannelMsg::ExitStatus { exit_status } => done.code = exit_status,
                    _ => {}
                }
            }
            Ok(())
        })
        .await?;
        // A folder that refuses the file closes the pipe: its own words say more.
        if done.code != 0 { Err(refused(&done)) } else { sent }
    }
}

/// Waits for a yes, which is a zero, or for a line. `1` and `2` come with a reason to stop.
async fn agreed<S: AsyncRead + Unpin>(stream: &mut S) -> Result<Vec<u8>> {
    within(ANSWER, async {
        let first = stream.read_u8().await?;
        if first == 0 {
            return Ok(Vec::new());
        }
        let mut line = Vec::new();
        loop {
            match stream.read_u8().await? {
                b'\n' => break,
                byte if line.len() < 4096 => line.push(byte),
                _ => return Err(Error::new("server", "answer too long")),
            }
        }
        if matches!(first, 1 | 2) {
            let text = String::from_utf8_lossy(&line).into_owned();
            return Err(Error::from_reply(550, text.trim_start_matches("scp: ")));
        }
        line.insert(0, first);
        Ok(line)
    })
    .await
}
