//! An FTP client written for this app. Libraries hide the raw answers, and those answers are
//! exactly what is needed to find hidden files and to explain a refusal.

use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, lookup_host};
use tokio::time::timeout;

use crate::error::{Error, Result, system_words};
use crate::listing;
use crate::model::{Entry, Hidden, Kind, Profile, Protocol, ServerInfo, join};
use crate::names::NameBook;
use crate::remote::{Log, Progress, Trust, copy};
use crate::time;
use crate::tls::Tls;

const CONNECT: Duration = Duration::from_secs(15);
const ANSWER: Duration = Duration::from_secs(45);
const DATA: Duration = Duration::from_secs(60);
/// How many items known by their name only are looked at one by one in each folder.
const NAMED: usize = 60;

pub trait Stream: AsyncRead + AsyncWrite + Send + Sync + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Sync + Unpin> Stream for T {}

pub struct Reply {
    pub code: u16,
    /// Every line, without the code.
    pub lines: Vec<Vec<u8>>,
}

impl Reply {
    pub fn text(&self) -> String {
        let lines: Vec<_> = self.lines.iter().map(|line| String::from_utf8_lossy(line).trim().to_owned()).collect();
        lines.into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
    }

    fn error(&self) -> Error {
        Error::from_reply(self.code, &self.text())
    }

    fn ok(self) -> Result<Self> {
        if (200..400).contains(&self.code) { Ok(self) } else { Err(self.error()) }
    }
}

/// How this server shows its hidden files, learned on the first folder that has some.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reveal {
    Unknown,
    /// With the options that this server understands.
    ListAll(&'static str),
    StatAll,
    Nothing,
}

enum Data {
    Ready(TcpStream),
    Waiting(TcpListener),
}

pub struct Ftp {
    control: Box<dyn Stream>,
    buffer: Vec<u8>,
    server: SocketAddr,
    local: IpAddr,
    tls: Option<Tls>,
    private_data: bool,
    features: Vec<String>,
    pub info: ServerInfo,
    names: NameBook,
    log: Log,
    active: bool,
    epsv: bool,
    cwd: Option<String>,
    reveal: Reveal,
    /// The bare names are asked too: consoles leave out of their lists what they cannot describe.
    ask_names: bool,
    /// A firewall lets the commands through, but not the connections that carry files.
    data_blocked: bool,
    pub home: String,
}

impl Ftp {
    pub async fn connect(
        profile: &Profile,
        password: &str,
        trust: &Trust,
        names: NameBook,
        log: Log,
        allow_plain: bool,
    ) -> Result<Self> {
        match Self::attempt(profile, password, trust, names.clone(), log.clone(), allow_plain, false).await {
            // Servers that only speak TLS 1.3 refuse the first try.
            Err(error) if error.code == "tls" && error.message.contains("ProtocolVersion") => {
                Self::attempt(profile, password, trust, names, log, allow_plain, true).await
            }
            other => other,
        }
    }

    async fn attempt(
        profile: &Profile,
        password: &str,
        trust: &Trust,
        names: NameBook,
        log: Log,
        allow_plain: bool,
        only_13: bool,
    ) -> Result<Self> {
        let mut tcp = open(&profile.host, profile.port()).await?;
        let (server, local) = (tcp.peer_addr()?, tcp.local_addr()?.ip());
        let implicit = profile.protocol == Protocol::FtpsImplicit;
        let mut tls = if profile.protocol == Protocol::Ftp {
            None
        } else {
            Some(Tls::new(&profile.host, trust.get(&profile.address()), only_13)?)
        };

        let mut buffer = Vec::new();
        let mut software = String::new();
        if !implicit {
            software = greeting(&mut tcp, &mut buffer, &log).await?;
            if tls.is_some() && !offer_tls(&mut tcp, &mut buffer, &log).await? {
                match profile.protocol {
                    Protocol::Ftps => return Err(Error::new("no_encryption", software)),
                    _ if !allow_plain => return Err(Error::new("plain_only", software)),
                    _ => tls = None,
                }
            }
        }
        // Anything received before the encryption starts is dropped, so nobody can slip in answers.
        let mut encryption = String::new();
        let mut control: Box<dyn Stream> = match &tls {
            Some(tls) => {
                buffer.clear();
                let stream = within(CONNECT, tls.wrap(tcp)).await?;
                encryption = version(&stream);
                log("info", &encryption);
                Box::new(stream)
            }
            None => Box::new(tcp),
        };
        if implicit {
            software = greeting(&mut control, &mut buffer, &log).await?;
        }

        let info = ServerInfo {
            protocol: if tls.is_some() { "FTPS" } else { "FTP" }.into(),
            software,
            encryption,
            ..Default::default()
        };
        let mut ftp = Self {
            control,
            buffer,
            server,
            local,
            tls,
            private_data: false,
            features: Vec::new(),
            info,
            names,
            log,
            active: profile.active,
            epsv: server.is_ipv6(),
            cwd: None,
            reveal: Reveal::Unknown,
            ask_names: profile.looks_like_console(),
            data_blocked: false,
            home: "/".into(),
        };
        ftp.login(profile, password).await?;
        ftp.prepare().await?;
        Ok(ftp)
    }

    async fn login(&mut self, profile: &Profile, password: &str) -> Result<()> {
        let user = if profile.user.is_empty() { "anonymous" } else { &profile.user };
        let mut answer = self.command_path("USER", user).await?;
        if answer.code == 331 {
            let password = if profile.user.is_empty() && password.is_empty() { "guest@" } else { password };
            answer = self.command_path("PASS", password).await?;
        }
        if answer.code != 230 && answer.code != 202 && answer.code != 232 {
            return Err(answer.error());
        }
        if self.tls.is_some() {
            self.command("PBSZ 0").await?;
            self.private_data = self.command("PROT P").await?.code == 200;
        }
        Ok(())
    }

    async fn prepare(&mut self) -> Result<()> {
        if let Ok(answer) = self.command("SYST").await
            && answer.code == 215
        {
            self.info.system = answer.text();
        }
        let answer = self.command("FEAT").await?;
        if answer.code == 211 {
            let count = answer.lines.len();
            let lines = answer.lines.iter().take(count.saturating_sub(1)).skip(1);
            self.features = lines.map(|line| String::from_utf8_lossy(line).trim().to_owned()).collect();
        }
        if self.has("UTF8") {
            self.command("OPTS UTF8 ON").await?;
        }
        if self.has("EPSV") {
            self.epsv = true;
        }
        self.command("TYPE I").await?.ok()?;
        let answer = self.command("PWD").await?;
        if answer.code == 257 {
            let text = answer.lines.first().cloned().unwrap_or_default();
            self.home = quoted(&text).map_or_else(|| "/".into(), |path| self.names.decode(&path));
        }
        self.info.features = self.features.clone();
        self.info.can_resume = self.has("REST") || self.features.is_empty();
        self.info.can_set_time = self.has("MFMT");
        self.info.can_copy = self.has("SITE COPY");
        self.info.can_hash = self.has("HASH") || self.has("XSHA256");
        self.info.can_chmod = !self.info.system.to_lowercase().contains("windows");
        Ok(())
    }

    fn has(&self, feature: &str) -> bool {
        self.features.iter().any(|line| {
            line.get(..feature.len()).is_some_and(|start| start.eq_ignore_ascii_case(feature))
                && line.as_bytes().get(feature.len()).is_none_or(|b| !b.is_ascii_alphanumeric())
        })
    }

    // ---------------------------------------------------------------- commands

    async fn send(&mut self, line: &[u8]) -> Result<()> {
        if line.contains(&b'\r') || line.contains(&b'\n') {
            return Err(Error::new("bad_name", String::from_utf8_lossy(line)));
        }
        let shown =
            if line.starts_with(b"PASS ") { "PASS ••••••".into() } else { String::from_utf8_lossy(line) };
        (self.log)("out", &shown);
        let mut bytes = line.to_vec();
        bytes.extend_from_slice(b"\r\n");
        within(ANSWER, async { Ok(self.control.write_all(&bytes).await?) }).await?;
        Ok(self.control.flush().await?)
    }

    pub async fn command(&mut self, line: &str) -> Result<Reply> {
        self.send(line.as_bytes()).await?;
        self.read_reply().await
    }

    /// A command followed by a name, with the bytes the server knows it by.
    async fn command_path(&mut self, verb: &str, path: &str) -> Result<Reply> {
        let mut line = verb.as_bytes().to_vec();
        line.push(b' ');
        line.extend(self.names.encode(path)?);
        self.send(&line).await?;
        self.read_reply().await
    }

    async fn read_reply(&mut self) -> Result<Reply> {
        let reply = within(ANSWER, read_reply(&mut self.control, &mut self.buffer)).await?;
        let last = reply.lines.len().saturating_sub(1);
        for (index, line) in reply.lines.iter().enumerate().take(40) {
            let mark = if index < last { '-' } else { ' ' };
            (self.log)("in", &format!("{}{mark}{}", reply.code, String::from_utf8_lossy(line)));
        }
        if reply.code == 421 {
            return Err(reply.error());
        }
        Ok(reply)
    }

    // ---------------------------------------------------------------- data connections

    async fn open_data(&mut self) -> Result<Data> {
        if self.active {
            let listener = TcpListener::bind((self.local, 0)).await?;
            let port = listener.local_addr()?.port();
            let line = match self.local {
                IpAddr::V4(ip) => {
                    let [a, b, c, d] = ip.octets();
                    format!("PORT {a},{b},{c},{d},{},{}", port >> 8, port & 255)
                }
                IpAddr::V6(ip) => format!("EPRT |2|{ip}|{port}|"),
            };
            self.command(&line).await?.ok()?;
            return Ok(Data::Waiting(listener));
        }
        if self.epsv {
            let answer = self.command("EPSV").await?;
            let port = answer.text().rsplit('|').nth(1).and_then(|port| port.parse().ok());
            if let (229, Some(port)) = (answer.code, port)
                && let Ok(stream) = self.dial(port).await
            {
                return Ok(Data::Ready(stream));
            }
            self.epsv = false;
        }
        let answer = self.command("PASV").await?.ok()?;
        let text = answer.text();
        let port = passive_port(&text).ok_or_else(|| Error::new("server", text))?;
        // The announced address is ignored: behind a router or on a console it is often wrong.
        Ok(Data::Ready(self.dial(port).await?))
    }

    async fn dial(&self, port: u16) -> Result<TcpStream> {
        let address = SocketAddr::new(self.server.ip(), port);
        within(CONNECT, async { Ok(TcpStream::connect(address).await?) })
            .await
            .map_err(|error| Error::new("data_blocked", error.message))
    }

    /// Starts a transfer command. `None` means the server had nothing to send.
    async fn start(&mut self, line: &[u8], offset: u64) -> Result<Option<Box<dyn Stream>>> {
        let data = self.open_data().await?;
        if offset > 0 {
            let answer = self.command(&format!("REST {offset}")).await?;
            if answer.code != 350 {
                return Err(Error::new("no_resume", answer.text()));
            }
        }
        self.send(line).await?;
        let answer = self.read_reply().await?;
        if (200..300).contains(&answer.code) {
            return Ok(None);
        }
        if !(100..200).contains(&answer.code) {
            return Err(answer.error());
        }
        let tcp = match data {
            Data::Ready(stream) => stream,
            Data::Waiting(listener) => within(CONNECT, async { Ok(listener.accept().await?.0) })
                .await
                .map_err(|error| Error::new("data_blocked", error.message))?,
        };
        tcp.set_nodelay(true).ok();
        Ok(Some(match (&self.tls, self.private_data) {
            (Some(tls), true) => Box::new(within(CONNECT, tls.wrap(tcp)).await?),
            _ => Box::new(tcp),
        }))
    }

    async fn finish(&mut self) -> Result<()> {
        self.read_reply().await?.ok().map(|_| ())
    }

    async fn fetch(&mut self, line: &str) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        if let Some(mut stream) = self.start(line.as_bytes(), 0).await? {
            let mut chunk = vec![0; 32 * 1024];
            loop {
                match within(DATA, async { Ok(stream.read(&mut chunk).await?) }).await {
                    Ok(0) => break,
                    Ok(count) => out.extend_from_slice(&chunk[..count]),
                    // Some servers close the encrypted channel without saying goodbye.
                    Err(error) if error.code == "connection_lost" && self.private_data => break,
                    Err(error) => return Err(error),
                }
            }
            drop(stream);
            self.finish().await?;
        }
        Ok(out)
    }

    // ---------------------------------------------------------------- folders

    pub async fn enter(&mut self, dir: &str) -> Result<()> {
        if self.cwd.as_deref() != Some(dir) {
            self.cwd = None;
            self.command_path("CWD", dir).await?.ok()?;
            self.cwd = Some(dir.to_owned());
        }
        Ok(())
    }

    /// Lists a folder with everything the server agrees to show.
    pub async fn list(&mut self, dir: &str) -> Result<Vec<Entry>> {
        self.enter(dir).await?;
        if self.data_blocked {
            return self.stat_all().await;
        }
        let normal = match self.list_normal().await {
            Err(error) if error.code == "data_blocked" => {
                // The command channel still works, and it can carry the list.
                let full = self.stat_all().await?;
                if full.is_empty() {
                    return Err(error);
                }
                self.data_blocked = true;
                return Ok(full);
            }
            other => other?,
        };
        let full = match self.reveal {
            Reveal::Nothing => Vec::new(),
            Reveal::ListAll(line) => self.list_all(line).await?,
            Reveal::StatAll => self.stat_all().await?,
            Reveal::Unknown => self.learn(&normal).await?,
        };
        let mut found = listing::merge(normal, full);
        if self.ask_names {
            let known = found.iter().map(|entry| entry.name.clone()).collect();
            found.extend(self.only_named(dir, known, NAMED).await?);
        }
        Ok(found)
    }

    /// The items that the server names, but leaves out of its lists. It happens on consoles, for
    /// everything the server is not allowed to describe.
    pub async fn only_named(&mut self, dir: &str, known: HashSet<String>, most: usize) -> Result<Vec<Entry>> {
        self.enter(dir).await?;
        let raw = match self.fetch("NLST").await {
            Ok(raw) => raw,
            Err(error) if error.is_connection() => return Err(error),
            Err(error) => {
                // Another refusal only concerns this folder.
                if error.code == "unsupported" {
                    self.ask_names = false;
                }
                return Ok(Vec::new());
            }
        };
        let mut missing: Vec<String> = raw
            .split(|&byte| byte == b'\n')
            .map(|line| self.names.decode(line.strip_suffix(b"\r").unwrap_or(line)))
            .map(|name| crate::model::base_name(&name).to_owned())
            .filter(|name| !matches!(name.as_str(), "" | "." | ".." | "/") && !known.contains(name))
            .collect();
        missing.sort();
        missing.dedup();
        let mut out = Vec::new();
        for (index, name) in missing.into_iter().enumerate() {
            // Each one costs a question, so a folder full of them is only named.
            let known = if index < most { self.stat(&join(dir, &name)).await? } else { None };
            let mut entry = known.unwrap_or_else(|| Entry { mtime: None, ..Entry::new(name, Kind::File) });
            entry.hidden = Some(if entry.mtime.is_some() || entry.size > 0 || entry.kind == Kind::Dir {
                Hidden::Server
            } else {
                Hidden::Closed
            });
            out.push(entry);
        }
        Ok(out)
    }

    async fn list_normal(&mut self) -> Result<Vec<Entry>> {
        if self.has("MLSD") || self.has("MLST") {
            match self.fetch("MLSD").await {
                Ok(raw) => return Ok(listing::parse_mlsd(&raw, &self.names)),
                Err(error) if error.is_connection() || error.code == "data_blocked" => return Err(error),
                // Some servers give up on the whole list for one item that they cannot read.
                Err(_) => {}
            }
        }
        let raw = self.fetch("LIST").await?;
        Ok(listing::parse_list(&raw, &self.names, time::now()))
    }

    async fn list_all(&mut self, line: &str) -> Result<Vec<Entry>> {
        match self.fetch(line).await {
            Ok(raw) => Ok(listing::parse_list(&raw, &self.names, time::now())),
            Err(error) if error.is_connection() => Err(error),
            Err(_) => Ok(Vec::new()),
        }
    }

    /// The same listing through the command channel. It also works when a firewall blocks the
    /// data connections.
    async fn stat_all(&mut self) -> Result<Vec<Entry>> {
        let answer = self.command("STAT -la").await?;
        if !(200..300).contains(&answer.code) {
            return Ok(Vec::new());
        }
        let raw = answer.lines.join(&b'\n');
        Ok(listing::parse_list(&raw, &self.names, time::now()))
    }

    /// Tries each way of asking for hidden files, and keeps the first that lists at least what
    /// the normal way lists. An empty folder teaches nothing.
    async fn learn(&mut self, normal: &[Entry]) -> Result<Vec<Entry>> {
        let covers = |full: &[Entry]| {
            !full.is_empty() && normal.iter().all(|entry| full.iter().any(|other| other.name == entry.name))
        };
        for line in ["LIST -la", "LIST -a"] {
            let full = self.list_all(line).await?;
            if covers(&full) {
                if !normal.is_empty() || full.iter().any(|entry| entry.hidden.is_some()) {
                    self.reveal = Reveal::ListAll(line);
                }
                return Ok(full);
            }
        }
        let full = self.stat_all().await?;
        if covers(&full) {
            self.reveal = Reveal::StatAll;
            return Ok(full);
        }
        if !normal.is_empty() {
            self.reveal = Reveal::Nothing;
        }
        Ok(Vec::new())
    }

    /// Asks for one name. Returns nothing when the server says it does not exist.
    pub async fn stat(&mut self, path: &str) -> Result<Option<Entry>> {
        let name = crate::model::base_name(path);
        if self.has("MLST") {
            let answer = self.command_path("MLST", path).await?;
            if answer.code == 250
                && let Some(mut entry) = answer.lines.iter().find_map(|line| listing::parse_facts(line, &self.names))
            {
                entry.hidden = Entry::new(name, entry.kind).hidden.or(entry.hidden);
                entry.name = name.to_owned();
                return Ok(Some(entry));
            }
        }
        // A folder first: some servers also give a size for folders.
        let back = self.cwd.take();
        if self.command_path("CWD", path).await?.code == 250 {
            if let Some(back) = back {
                self.enter(&back).await?;
            }
            return Ok(Some(Entry::new(name, Kind::Dir)));
        }
        self.cwd = back;
        let size = self.command_path("SIZE", path).await?;
        let mut entry = Entry::new(name, Kind::File);
        if size.code == 213 {
            entry.size = size.text().trim().parse().unwrap_or(0);
        }
        let date = self.command_path("MDTM", path).await?;
        if date.code == 213 {
            entry.mtime = time::parse_ftp(&date.text());
            entry.precise = entry.mtime.is_some();
        }
        Ok((size.code == 213 || date.code == 213).then_some(entry))
    }

    /// Which listing commands work in this folder, and how many items each one shows.
    pub async fn compare_methods(&mut self, dir: &str) -> Result<Vec<(String, Option<usize>)>> {
        self.enter(dir).await?;
        let mut out = Vec::new();
        for line in ["LIST", "LIST -la", "LIST -a", "MLSD", "NLST"] {
            let count = match self.fetch(line).await {
                Ok(raw) if line == "MLSD" => Some(listing::parse_mlsd(&raw, &self.names).len()),
                Ok(raw) if line == "NLST" => Some(count_names(&raw)),
                Ok(raw) => Some(listing::parse_list(&raw, &self.names, time::now()).len()),
                Err(error) if error.is_connection() => return Err(error),
                Err(_) => None,
            };
            out.push((line.to_owned(), count));
        }
        let count = self.stat_all().await?.len();
        out.push(("STAT -la".into(), (count > 0).then_some(count)));
        Ok(out)
    }

    // ---------------------------------------------------------------- changes

    pub async fn make_dir(&mut self, path: &str) -> Result<()> {
        self.command_path("MKD", path).await?.ok().map(|_| ())
    }

    pub async fn remove_file(&mut self, path: &str) -> Result<()> {
        self.command_path("DELE", path).await?.ok().map(|_| ())
    }

    pub async fn remove_dir(&mut self, path: &str) -> Result<()> {
        // Many servers refuse to remove the folder they are standing in.
        if self.cwd.as_deref().is_some_and(|cwd| cwd.starts_with(path)) {
            self.enter(crate::model::parent(path)).await?;
        }
        self.command_path("RMD", path).await?.ok().map(|_| ())
    }

    pub async fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        self.command_path("RNFR", from).await?.ok()?;
        self.cwd = None;
        self.command_path("RNTO", to).await?.ok().map(|_| ())
    }

    pub async fn chmod(&mut self, path: &str, mode: u32) -> Result<()> {
        self.command_path(&format!("SITE CHMOD {mode:03o}"), path).await?.ok().map(|_| ())
    }

    pub async fn set_time(&mut self, path: &str, at: i64) -> Result<()> {
        if !self.info.can_set_time {
            return Ok(());
        }
        self.command_path(&format!("MFMT {}", time::format_ftp(at)), path).await?.ok().map(|_| ())
    }

    /// ProFTPD and a few others copy by themselves.
    pub async fn copy(&mut self, from: &str, to: &str) -> Result<()> {
        if !self.info.can_copy {
            return Err(Error::new("unsupported", ""));
        }
        self.command_path("SITE CPFR", from).await?.ok()?;
        self.command_path("SITE CPTO", to).await?.ok().map(|_| ())
    }

    pub async fn space(&mut self, dir: &str) -> Result<Option<(u64, Option<u64>)>> {
        if !self.has("AVBL") {
            return Ok(None);
        }
        let answer = self.command_path("AVBL", dir).await?;
        let free = answer.text().split_whitespace().find_map(|word| word.parse().ok());
        Ok(free.filter(|_| answer.code == 213).map(|free| (free, None)))
    }

    pub async fn sha256(&mut self, path: &str) -> Result<Option<String>> {
        let answer = if self.has("HASH") {
            if self.command("OPTS HASH SHA-256").await?.code != 200 {
                return Ok(None);
            }
            self.command_path("HASH", path).await?
        } else if self.has("XSHA256") {
            self.command_path("XSHA256", path).await?
        } else {
            return Ok(None);
        };
        let hash = |word: &str| word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit());
        Ok(answer.text().split_whitespace().find(|word| hash(word)).map(str::to_lowercase))
    }

    pub async fn raw(&mut self, line: &str) -> Result<serde_json::Value> {
        let verb = line.split(' ').next().unwrap_or("").to_ascii_uppercase();
        if matches!(verb.as_str(), "LIST" | "NLST" | "MLSD") {
            let raw = self.fetch(line).await?;
            return Ok(json!({ "code": 226, "text": String::from_utf8_lossy(&raw) }));
        }
        if matches!(
            verb.as_str(),
            "RETR"
                | "STOR"
                | "APPE"
                | "STOU"
                | "PORT"
                | "PASV"
                | "EPSV"
                | "EPRT"
                | "REST"
                | "AUTH"
                | "PROT"
                | "TYPE"
                | "QUIT"
        ) {
            return Err(Error::new("console_command", verb));
        }
        self.cwd = None;
        self.reveal = Reveal::Unknown;
        let answer = self.command(line).await?;
        Ok(json!({ "code": answer.code, "text": answer.text() }))
    }

    pub async fn keep_alive(&mut self) -> Result<()> {
        self.command("NOOP").await.map(|_| ())
    }

    pub async fn quit(mut self) {
        let _ = timeout(Duration::from_secs(2), self.command("QUIT")).await;
    }

    // ---------------------------------------------------------------- files

    pub async fn download<W: AsyncWrite + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        sink: &mut W,
        progress: &Progress,
    ) -> Result<()> {
        let mut line = b"RETR ".to_vec();
        line.extend(self.names.encode(path)?);
        if let Some(mut stream) = self.start(&line, offset).await? {
            copy(&mut stream, sink, progress, DATA, self.private_data).await?;
            drop(stream);
            self.finish().await?;
        }
        Ok(())
    }

    pub async fn upload<R: AsyncRead + Unpin>(
        &mut self,
        path: &str,
        offset: u64,
        source: &mut R,
        progress: &Progress,
    ) -> Result<()> {
        let mut line = b"STOR ".to_vec();
        line.extend(self.names.encode(path)?);
        let Some(mut stream) = self.start(&line, offset).await? else {
            return Err(Error::new("server", "no data connection"));
        };
        copy(source, &mut stream, progress, DATA, false).await?;
        stream.shutdown().await.ok();
        drop(stream);
        self.finish().await
    }
}

async fn open(host: &str, port: u16) -> Result<TcpStream> {
    let addresses: Vec<_> = within(CONNECT, async {
        lookup_host((host, port))
            .await
            .map(Iterator::collect)
            .map_err(|error| Error::new("bad_host", system_words(&error)))
    })
    .await?;
    let mut last = Error::new("bad_host", host);
    for address in addresses {
        match within(CONNECT, async { Ok(TcpStream::connect(address).await?) }).await {
            Ok(stream) => {
                stream.set_nodelay(true).ok();
                return Ok(stream);
            }
            Err(error) => last = error,
        }
    }
    Err(last)
}

pub async fn within<T>(limit: Duration, work: impl Future<Output = Result<T>>) -> Result<T> {
    timeout(limit, work).await.unwrap_or_else(|_| Err(Error::new("timeout", "")))
}

fn version(stream: &tokio_rustls::client::TlsStream<TcpStream>) -> String {
    match stream.get_ref().1.protocol_version() {
        Some(rustls::ProtocolVersion::TLSv1_3) => "TLS 1.3".into(),
        Some(rustls::ProtocolVersion::TLSv1_2) => "TLS 1.2".into(),
        _ => "TLS".into(),
    }
}

async fn greeting<S: AsyncRead + Unpin + ?Sized>(stream: &mut S, buffer: &mut Vec<u8>, log: &Log) -> Result<String> {
    loop {
        let banner = within(ANSWER, read_reply(stream, buffer)).await?;
        log("in", &format!("{} {}", banner.code, banner.text()));
        // 120 means "ready in a few minutes".
        if banner.code != 120 {
            return Ok(banner.ok()?.text());
        }
    }
}

/// Asks for encryption before any password leaves this computer.
async fn offer_tls(tcp: &mut TcpStream, buffer: &mut Vec<u8>, log: &Log) -> Result<bool> {
    log("out", "AUTH TLS");
    tcp.write_all(b"AUTH TLS\r\n").await?;
    let answer = within(ANSWER, read_reply(tcp, buffer)).await?;
    log("in", &format!("{} {}", answer.code, answer.text()));
    Ok(answer.code == 234)
}

async fn read_line<S: AsyncRead + Unpin + ?Sized>(stream: &mut S, buffer: &mut Vec<u8>) -> Result<Vec<u8>> {
    loop {
        if let Some(end) = buffer.iter().position(|&b| b == b'\n') {
            let mut line: Vec<u8> = buffer.drain(..=end).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(line);
        }
        if buffer.len() > 1 << 20 {
            return Err(Error::new("server", "answer too long"));
        }
        let mut chunk = [0; 4096];
        let count = stream.read(&mut chunk).await?;
        if count == 0 {
            return Err(Error::new("connection_lost", ""));
        }
        buffer.extend_from_slice(&chunk[..count]);
    }
}

async fn read_reply<S: AsyncRead + Unpin + ?Sized>(stream: &mut S, buffer: &mut Vec<u8>) -> Result<Reply> {
    let first = read_line(stream, buffer).await?;
    let code = std::str::from_utf8(first.get(..3).unwrap_or_default())
        .ok()
        .and_then(|text| text.parse::<u16>().ok())
        .ok_or_else(|| Error::new("not_ftp", String::from_utf8_lossy(&first)))?;
    let mut lines = vec![first.get(4..).unwrap_or_default().to_vec()];
    if first.get(3) == Some(&b'-') {
        let end = format!("{code} ").into_bytes();
        let middle = format!("{code}-").into_bytes();
        loop {
            let line = read_line(stream, buffer).await?;
            if line.starts_with(&end) || line == end[..3] {
                lines.push(line.get(4..).unwrap_or_default().to_vec());
                break;
            }
            // Lines may repeat the code or not, both exist.
            lines.push(line.strip_prefix(middle.as_slice()).unwrap_or(&line).to_vec());
        }
    }
    Ok(Reply { code, lines })
}

/// How many items a list of names holds, without the folder itself and its parent.
fn count_names(raw: &[u8]) -> usize {
    raw.split(|&byte| byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| !matches!(*line, b"" | b"." | b".."))
        .count()
}

/// `257 "/a ""quoted"" path" is current`: quotes inside the path are doubled.
fn quoted(line: &[u8]) -> Option<Vec<u8>> {
    let start = line.iter().position(|&b| b == b'"')? + 1;
    let mut out = Vec::new();
    let mut at = start;
    while at < line.len() {
        if line[at] == b'"' {
            if line.get(at + 1) != Some(&b'"') {
                return Some(out);
            }
            at += 1;
        }
        out.push(line[at]);
        at += 1;
    }
    None
}

fn passive_port(text: &str) -> Option<u16> {
    let numbers: Vec<u16> = text
        .split(|c: char| !(c.is_ascii_digit() || c == ','))
        .find(|part| part.matches(',').count() == 5)?
        .split(',')
        .filter_map(|part| part.parse().ok())
        .collect();
    let [.., high, low] = numbers[..] else { return None };
    (high < 256 && low < 256).then_some(high << 8 | low)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passive_answers() {
        assert_eq!(passive_port("Entering Passive Mode (0,0,0,0,160,41)"), Some(160 * 256 + 41));
        assert_eq!(passive_port("Entering Passive Mode 10,0,0,1,4,1."), Some(1025));
        assert_eq!(passive_port("Entering Passive Mode"), None);
    }

    #[test]
    fn current_folder_with_quotes() {
        assert_eq!(quoted(br#""/a ""b"" c" is the current directory"#).unwrap(), br#"/a "b" c"#);
        assert_eq!(quoted(b"/a"), None);
    }

    #[tokio::test]
    async fn answers_on_several_lines() {
        let raw = b"211-Features:\r\n UTF8\r\n211-MDTM\r\n211 End\r\n200 ok\r\n";
        let mut stream = &raw[..];
        let mut buffer = Vec::new();
        let reply = read_reply(&mut stream, &mut buffer).await.unwrap();
        assert_eq!(reply.code, 211);
        assert_eq!(reply.lines, [&b"Features:"[..], b" UTF8", b"MDTM", b"End"]);
        assert_eq!(read_reply(&mut stream, &mut buffer).await.unwrap().code, 200);
    }
}
