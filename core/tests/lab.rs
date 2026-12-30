//! Runs the engine against the real servers of `tests/servers/lab.sh`.
//! `npm run test:lab` starts them, then runs this file.
#![cfg(feature = "lab")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rivftp_core::App;
use serde_json::{Value, json};
use tempfile::TempDir;

const VSFTPD: Server = Server { port: 2101, protocol: "ftp", folder: "vsftpd" };
const VSFTPD_TLS: Server = Server { port: 2102, protocol: "ftps", folder: "vsftpd-tls" };
const PROFTPD: Server = Server { port: 2103, protocol: "ftp", folder: "proftpd" };
const PUREFTPD: Server = Server { port: 2104, protocol: "ftp", folder: "pureftpd" };
const OPENSSH: Server = Server { port: 2105, protocol: "sftp", folder: "sftp" };
const SCP: Server = Server { port: 2108, protocol: "scp", folder: "scp" };
const CONSOLE: Server = Server { port: 2106, protocol: "ftp", folder: "console" };
const ALL: [Server; 7] = [VSFTPD, VSFTPD_TLS, PROFTPD, PUREFTPD, OPENSSH, SCP, CONSOLE];

#[derive(Clone, Copy)]
struct Server {
    port: u16,
    protocol: &'static str,
    folder: &'static str,
}

impl Server {
    fn profile(&self) -> Value {
        json!({ "host": "127.0.0.1", "port": self.port, "protocol": self.protocol, "user": "rivlab", "parallel": 3 })
    }

    fn disk(&self) -> PathBuf {
        Path::new("/tmp/rivftp-lab").join(self.folder)
    }

    /// A folder on the server for one test, so that all of them can run at the same time.
    /// Returns its path for the client and on the disk.
    fn work(&self, name: &str) -> (String, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        unsafe extern "C" {
            fn umask(mask: u32) -> u32;
        }
        // SAFETY: changes a number of this process. The account of the lab must be able to change
        // what the tests write, whoever runs them.
        unsafe { umask(0) };
        let disk = self.disk().join("work").join(name);
        std::fs::remove_dir_all(&disk).ok();
        std::fs::create_dir(&disk).unwrap();
        std::fs::set_permissions(&disk, std::fs::Permissions::from_mode(0o777)).unwrap();
        (format!("{}/work/{name}", self.root()), disk)
    }

    /// SFTP is not locked in the demo folder, the FTP servers are.
    fn root(&self) -> String {
        if matches!(self.protocol, "sftp" | "scp") { self.disk().display().to_string() } else { String::new() }
    }
}

struct Bench {
    app: Arc<App>,
    dir: TempDir,
    log: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
        let events = {
            let log = log.clone();
            Arc::new(move |name: &str, data: Value| log.lock().unwrap().push((name.to_owned(), data)))
        };
        Self { app: App::new(dir.path().join("data"), events), dir, log }
    }

    async fn call(&self, name: &str, args: Value) -> Value {
        self.try_call(name, args).await.unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    async fn try_call(&self, name: &str, args: Value) -> Result<Value, rivftp_core::Error> {
        self.app.call(name, args).await
    }

    /// Connects, accepting the lab certificate or key the way a user would.
    async fn connect(&self, server: Server) -> String {
        let args = json!({ "session": server.folder, "profile": server.profile(), "password": "rivlab-pass" });
        match self.try_call("session.open", args.clone()).await {
            Ok(_) => {}
            Err(error) => {
                assert!(matches!(error.code, "cert_unknown" | "host_unknown"), "{error}");
                let address = format!("127.0.0.1:{}", server.port);
                let fingerprint = &error.detail["fingerprint"];
                self.call("trust.add", json!({ "address": address, "fingerprint": fingerprint })).await;
                self.call("session.open", args).await;
            }
        }
        server.folder.to_owned()
    }

    async fn list(&self, session: &str, path: &str) -> BTreeMap<String, Value> {
        let listing = self.call("remote.list", json!({ "session": session, "path": path })).await;
        let entries = listing["entries"].as_array().unwrap().clone();
        entries.into_iter().map(|entry| (entry["name"].as_str().unwrap().to_owned(), entry)).collect()
    }

    /// Waits until every transfer is over, and returns them.
    async fn settle(&self) -> Vec<Value> {
        for _ in 0..600 {
            let all = self.call("app.start", json!({})).await["transfers"].as_array().unwrap().clone();
            let busy = |job: &Value| matches!(job["state"].as_str(), Some("waiting" | "running"));
            if !all.is_empty() && !all.iter().any(busy) {
                return all;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the transfers never ended");
    }

    fn sent(&self, session: &str) -> Vec<String> {
        let log = self.log.lock().unwrap();
        log.iter()
            .filter(|(name, data)| name == "log" && data["session"] == session && data["way"] == "out")
            .map(|(_, data)| data["text"].as_str().unwrap().to_owned())
            .collect()
    }
}

fn names(map: &BTreeMap<String, Value>) -> Vec<&str> {
    map.keys().map(String::as_str).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn hidden_files_show_up_on_every_server() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let list = bench.list(&session, &format!("{}/", server.root())).await;
        for name in [".bashrc", ".git", ".ssh"] {
            let entry = list.get(name).unwrap_or_else(|| panic!("{}: {name} is missing", server.folder));
            assert_eq!(entry["hidden"], "dot", "{}: {name}", server.folder);
        }
        assert_eq!(list["backups"]["hidden"], Value::Null, "{}", server.folder);
        assert_eq!(list["backups"]["kind"], "dir");
        let web = bench.list(&session, &format!("{}/public_html", server.root())).await;
        assert_eq!(
            names(&web),
            [".htaccess", ".user.ini", ".well-known", "css", "images", "index.html"],
            "{}",
            server.folder
        );
        assert_eq!(web[".htaccess"]["size"], 17, "{}", server.folder);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_deep_look_finds_what_no_listing_shows() {
    let bench = Bench::new();
    let session = bench.connect(PROFTPD).await;
    let list = bench.list(&session, "/").await;
    assert!(!list.contains_key(".env"), "ProFTPD is set to never list .env");

    let look = |path: &str, names: Value| {
        let args = json!({ "session": session, "task": "t", "path": path, "names": names });
        bench.call("task.deepLook", args)
    };
    let found = look("/", json!([])).await;
    let found: Vec<_> = found.as_array().unwrap().iter().map(|e| (e["name"].as_str().unwrap(), &e["hidden"])).collect();
    assert_eq!(found, [(".env", &json!("unlisted"))]);
    let found = look("/backups", json!(["secret-report.txt", "../etc"])).await;
    assert_eq!(found[0]["name"], "secret-report.txt");
    assert_eq!(found[0]["size"], 14);

    // Found means usable: it opens like any other file.
    let file = bench.call("file.read", json!({ "session": session, "path": "/.env" })).await;
    assert_eq!(file["text"], "APP_ENV=demo\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_firewall_does_not_prevent_browsing() {
    // The commands reach vsftpd through 127.0.0.2, where none of its other ports can be reached.
    let door = tokio::net::TcpListener::bind("127.0.0.2:0").await.unwrap();
    let port = door.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = door.accept().await {
            tokio::spawn(async move {
                let mut server = tokio::net::TcpStream::connect("127.0.0.1:2101").await.unwrap();
                tokio::io::copy_bidirectional(&mut client, &mut server).await.ok();
            });
        }
    });
    let bench = Bench::new();
    let mut profile = VSFTPD.profile();
    profile["host"] = "127.0.0.2".into();
    profile["port"] = port.into();
    bench.call("session.open", json!({ "session": "s", "profile": profile, "password": "rivlab-pass" })).await;
    for path in ["/", "/public_html"] {
        let list = bench.list("s", path).await;
        assert!(list.keys().any(|name| name.starts_with('.')), "{:?}", names(&list));
    }
    // A file does need the other connection, and the reason is clear.
    let error = bench.try_call("file.read", json!({ "session": "s", "path": "/.env" })).await.unwrap_err();
    assert_eq!(error.code, "data_blocked");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_stays_a_refusal() {
    for server in [VSFTPD, VSFTPD_TLS, PROFTPD, PUREFTPD, OPENSSH, SCP] {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let path = format!("{}/locked", server.root());
        let error = bench.try_call("remote.list", json!({ "session": session, "path": path })).await.unwrap_err();
        assert!(matches!(error.code, "denied" | "server" | "not_found"), "{}: {error}", server.folder);
        // The connection still works afterwards.
        assert!(!bench.list(&session, &format!("{}/", server.root())).await.is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_kind_of_name_can_be_read_renamed_and_deleted() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let dir = format!("{}/logs", server.root());
        let list = bench.list(&session, &dir).await;
        for (name, text) in
            [("my notes  2026.txt", "notes with spaces\n"), ("été à Noël.txt", "accent\n"), ("café.txt", "old name\n")]
        {
            assert!(list.contains_key(name), "{}: {name} missing in {:?}", server.folder, names(&list));
            let path = format!("{dir}/{name}");
            let file = bench.call("file.read", json!({ "session": session, "path": path })).await;
            assert_eq!(file["text"], text, "{}: {name}", server.folder);
        }
        let (from, to) = (format!("{dir}/café.txt"), format!("{dir}/renamed [1].txt"));
        bench.call("remote.rename", json!({ "session": session, "from": from, "to": to })).await;
        assert!(server.disk().join("logs/renamed [1].txt").exists(), "{}", server.folder);
        bench.call("remote.rename", json!({ "session": session, "from": to, "to": from })).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn files_travel_both_ways_unchanged() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let here = bench.dir.path().join("in");
        std::fs::create_dir(&here).unwrap();
        let items = json!([{ "path": format!("{}/backups", server.root()), "kind": "dir" }]);
        bench
            .call("transfer.start", json!({ "session": session, "way": "download", "items": items, "into": here }))
            .await;
        for job in bench.settle().await {
            assert_eq!(job["state"], "done", "{}: {job}", server.folder);
        }
        for file in ["site-2025.zip", "2025/photos.tar"] {
            let (a, b) = (
                std::fs::read(server.disk().join("backups").join(file)),
                std::fs::read(here.join("backups").join(file)),
            );
            assert!(a.unwrap() == b.unwrap(), "{}: {file} changed on the way", server.folder);
        }

        // Back up to the server under another name, with an empty file and a deep folder.
        let up = bench.dir.path().join(format!("up-{}", server.port));
        std::fs::create_dir_all(up.join("deep/er")).unwrap();
        std::fs::write(up.join("deep/er/.hidden"), b"dot").unwrap();
        std::fs::write(up.join("empty"), b"").unwrap();
        std::fs::copy(here.join("backups/site-2025.zip"), up.join("big.bin")).unwrap();
        let items = json!([{ "path": up, "kind": "dir" }]);
        let (into, disk) = server.work("travel");
        bench.call("transfer.clear", json!({})).await;
        bench
            .call("transfer.start", json!({ "session": session, "way": "upload", "items": items, "into": into }))
            .await;
        for job in bench.settle().await {
            assert_eq!(job["state"], "done", "{}: {job}", server.folder);
        }
        let there = disk.join(up.file_name().unwrap());
        assert!(std::fs::read(there.join("big.bin")).unwrap() == std::fs::read(up.join("big.bin")).unwrap());
        assert_eq!(std::fs::read(there.join("deep/er/.hidden")).unwrap(), b"dot");
        assert_eq!(std::fs::read(there.join("empty")).unwrap(), b"");

        // Deleting the folder takes its hidden files too.
        let path = format!("{into}/{}", up.file_name().unwrap().to_str().unwrap());
        let targets = json!([{ "path": path, "kind": "dir" }]);
        let done = bench
            .call("task.delete", json!({ "session": session, "task": "d", "path": into, "targets": targets }))
            .await;
        assert_eq!(done["failed"], json!([]), "{}", server.folder);
        assert!(!there.exists(), "{}", server.folder);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_download_continues_where_it_stopped() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let whole = std::fs::read(server.disk().join("backups/site-2025.zip")).unwrap();
        let local = bench.dir.path().join("site-2025.zip");
        std::fs::write(&local, &whole[..1_234_567]).unwrap();
        let items = json!([{ "path": format!("{}/backups/site-2025.zip", server.root()), "kind": "file", "size": whole.len() }]);
        let args = json!({ "session": session, "way": "download", "items": items, "into": bench.dir.path(), "choice": "resume" });
        bench.call("transfer.start", args).await;
        assert_eq!(bench.settle().await[0]["state"], "done", "{}", server.folder);
        assert!(std::fs::read(&local).unwrap() == whole, "{}", server.folder);
        if !matches!(server.protocol, "sftp" | "scp") {
            assert!(bench.sent(&session).contains(&"REST 1234567".to_owned()), "{}", server.folder);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cut_upload_continues_where_it_stopped() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let whole: Vec<u8> = (0..900_000_u32).map(|n| (n * 7 % 251) as u8).collect();
        let name = format!("cut-{}.bin", server.port);
        std::fs::write(bench.dir.path().join(&name), &whole).unwrap();
        let (into, disk) = server.work("cut");
        let start = |choice: &str| {
            let items = json!([{ "path": bench.dir.path().join(&name), "kind": "file" }]);
            bench.call(
                "transfer.start",
                json!({ "session": session, "way": "upload", "items": items, "into": into, "choice": choice }),
            )
        };
        start("replace").await;
        bench.settle().await;
        let there = disk.join(&name);
        std::fs::File::options().write(true).open(&there).unwrap().set_len(400_001).unwrap();
        bench.call("transfer.clear", json!({})).await;
        start("resume").await;
        assert_eq!(bench.settle().await[0]["state"], "done", "{}", server.folder);
        assert!(std::fs::read(&there).unwrap() == whole, "{}", server.folder);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_existing_file_is_never_replaced_without_an_answer() {
    let bench = Bench::new();
    let session = bench.connect(VSFTPD).await;
    let local = bench.dir.path().join("index.html");
    std::fs::write(&local, "mine").unwrap();
    let start = || {
        let items = json!([{ "path": "/public_html/index.html", "kind": "file" }]);
        bench.call(
            "transfer.start",
            json!({ "session": session, "way": "download", "items": items, "into": bench.dir.path() }),
        )
    };
    start().await;
    let job = bench.settle().await.remove(0);
    assert_eq!(job["state"], "conflict");
    assert_eq!(job["existing"]["size"], 4);
    assert_eq!(std::fs::read(&local).unwrap(), b"mine");

    bench.call("transfer.answer", json!({ "ids": [job["id"]], "choice": "rename" })).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let job = bench.settle().await.remove(0);
    assert_eq!((&job["state"], &job["name"]), (&json!("done"), &json!("index (2).html")));
    assert_eq!(std::fs::read(&local).unwrap(), b"mine");

    // A paused question is still a question afterwards.
    bench.call("transfer.clear", json!({})).await;
    start().await;
    let id = bench.settle().await[0]["id"].clone();
    bench.call("transfer.pause", json!({ "ids": [id] })).await;
    bench.call("transfer.resume", json!({ "ids": [id] })).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(bench.settle().await[0]["state"], "conflict");
}

#[tokio::test(flavor = "multi_thread")]
async fn pausing_and_resuming_gives_the_same_file() {
    let bench = Bench::new();
    let session = bench.connect(PUREFTPD).await;
    let (dir, disk) = PUREFTPD.work("pause");
    let big = disk.join("huge.bin");
    let whole: Vec<u8> = (0..120_000_000_u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    std::fs::write(&big, &whole).unwrap();
    let items = json!([{ "path": format!("{dir}/huge.bin"), "kind": "file", "size": whole.len() }]);
    bench
        .call(
            "transfer.start",
            json!({ "session": session, "way": "download", "items": &items, "into": bench.dir.path() }),
        )
        .await;
    let part = bench.dir.path().join("huge.bin");
    while std::fs::metadata(&part).map_or(0, |info| info.len()) < 1_000_000 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    bench.call("transfer.pause", json!({ "ids": [1] })).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let half = std::fs::metadata(&part).unwrap().len();
    assert!(half < whole.len() as u64, "too fast to test a pause");
    assert_eq!(bench.settle().await[0]["state"], "paused");
    bench.call("transfer.resume", json!({ "ids": [1] })).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(bench.settle().await[0]["state"], "done");
    assert!(std::fs::read(bench.dir.path().join("huge.bin")).unwrap() == whole);
    assert!(bench.sent(&session).iter().any(|line| line.starts_with("REST ")));

    // Cancelling, on the other hand, leaves nothing behind.
    std::fs::remove_file(bench.dir.path().join("huge.bin")).unwrap();
    bench
        .call(
            "transfer.start",
            json!({ "session": session, "way": "download", "items": items, "into": bench.dir.path() }),
        )
        .await;
    while std::fs::metadata(&part).map_or(0, |info| info.len()) < 1_000_000 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    bench.call("transfer.cancel", json!({ "ids": [2] })).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!part.exists() && !bench.dir.path().join("huge.bin").exists());
    std::fs::remove_file(big).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn many_encrypted_files_with_required_session_reuse() {
    let bench = Bench::new();
    let session = bench.connect(VSFTPD_TLS).await;
    let (dir, _) = VSFTPD_TLS.work("many");
    let up = bench.dir.path().join("many");
    std::fs::create_dir(&up).unwrap();
    for n in 0..60 {
        std::fs::write(up.join(format!("{n}.txt")), format!("file {n}")).unwrap();
    }
    let items = json!([{ "path": up, "kind": "dir" }]);
    bench
        .call(
            "transfer.start",
            json!({ "session": session, "way": "upload", "items": items, "into": PathBuf::from(&dir) }),
        )
        .await;
    let jobs = bench.settle().await;
    assert_eq!(jobs.len(), 60);
    for job in jobs {
        assert_eq!(job["state"], "done", "{job}");
    }
    let targets = json!([{ "path": format!("{dir}/many"), "kind": "dir" }]);
    bench.call("task.delete", json!({ "session": session, "task": "d", "path": "/", "targets": targets })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_secret_is_sent_in_clear_without_a_yes() {
    let bench = Bench::new();
    let mut args = json!({ "session": "s", "profile": VSFTPD.profile(), "password": "rivlab-pass" });
    args["profile"]["protocol"] = "auto".into();
    assert_eq!(bench.try_call("session.open", args.clone()).await.unwrap_err().code, "plain_only");
    assert!(!bench.sent("s").iter().any(|line| line.starts_with("USER") || line.starts_with("PASS")));
    args["allowPlain"] = true.into();
    let opened = bench.call("session.open", args.clone()).await;
    assert_eq!(opened["info"]["encryption"], "");
    let log = bench.log.lock().unwrap();
    assert!(!log.iter().any(|(_, data)| data.to_string().contains("rivlab-pass")), "the password is in the log");
}

#[tokio::test(flavor = "multi_thread")]
async fn encryption_is_found_alone_and_strangers_are_announced() {
    let bench = Bench::new();
    let mut args = json!({ "session": "s", "profile": VSFTPD_TLS.profile(), "password": "rivlab-pass" });
    args["profile"]["protocol"] = "auto".into();
    let error = bench.try_call("session.open", args.clone()).await.unwrap_err();
    assert_eq!((error.code, &error.detail["selfSigned"]), ("cert_unknown", &json!(true)));
    bench.call("trust.add", json!({ "address": "127.0.0.1:2102", "fingerprint": error.detail["fingerprint"] })).await;
    let opened = bench.call("session.open", args.clone()).await;
    assert_eq!(opened["info"]["encryption"], "TLS 1.2");

    // Another certificate on the same address is a warning, not a shrug.
    bench.call("trust.add", json!({ "address": "127.0.0.1:2102", "fingerprint": "AA:BB" })).await;
    assert_eq!(bench.try_call("session.open", args).await.unwrap_err().code, "cert_changed");
    let ssh = json!({ "session": "s", "profile": OPENSSH.profile(), "password": "x" });
    assert_eq!(bench.try_call("session.open", ssh.clone()).await.unwrap_err().code, "host_unknown");
    bench.call("trust.add", json!({ "address": "127.0.0.1:2105", "fingerprint": "SHA256:other" })).await;
    assert_eq!(bench.try_call("session.open", ssh).await.unwrap_err().code, "host_changed");
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_passwords_and_ssh_keys() {
    let bench = Bench::new();
    // Servers answer slowly to a wrong password, on purpose: all of them are asked together.
    let wrong = [VSFTPD, PUREFTPD, PROFTPD].map(|server| async move {
        let args = json!({ "session": "s", "profile": server.profile(), "password": "nope" });
        assert_eq!(Bench::new().try_call("session.open", args).await.unwrap_err().code, "login", "{}", server.folder);
    });
    futures::future::join_all(wrong).await;
    bench.connect(OPENSSH).await;
    let mut args = json!({ "session": "s", "profile": OPENSSH.profile(), "password": "nope" });
    assert_eq!(bench.try_call("session.open", args.clone()).await.unwrap_err().code, "login");
    args["profile"]["keyFile"] = "/tmp/rivftp-lab/userkey".into();
    assert_eq!(bench.try_call("session.open", args.clone()).await.unwrap_err().code, "key_locked");
    args["password"] = "open sesame".into();
    bench.call("session.open", args).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn editing_keeps_a_copy_and_notices_other_people() {
    for server in [PROFTPD, OPENSSH, SCP] {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let path = format!("{}/public_html/css/style.css", server.root());
        let disk = server.disk().join("public_html/css/style.css");
        std::fs::write(&disk, "a\r\nb\r\n").unwrap();
        let file = bench.call("file.read", json!({ "session": session, "path": path })).await;
        assert_eq!(file["crlf"], true);
        let mut save = json!({
            "session": session, "path": path, "text": "a\nc\n", "encoding": file["encoding"], "crlf": true,
            "expected": file["entry"],
        });
        let saved = bench.call("file.write", save.clone()).await;
        assert_eq!(std::fs::read(&disk).unwrap(), b"a\r\nc\r\n");
        assert_eq!(std::fs::read(saved["backup"].as_str().unwrap()).unwrap(), b"a\r\nb\r\n");
        let versions = bench.call("file.versions", json!({ "session": session, "path": path })).await;
        assert_eq!(versions[0]["path"], saved["backup"]);

        std::fs::write(&disk, "someone else").unwrap();
        let error = bench.try_call("file.write", save.clone()).await.unwrap_err();
        assert_eq!(error.code, "changed_on_server");
        assert_eq!(std::fs::read(&disk).unwrap(), b"someone else");
        save["force"] = true.into();
        bench.call("file.write", save).await;
        std::fs::write(&disk, "body { margin: 0; }\n").unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tools_on_a_whole_folder() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let root = format!("{}/public_html", server.root());
        let ask = |name: &'static str, more: Value| {
            let mut args = json!({ "session": session, "task": "t", "path": root });
            args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            bench.call(name, args)
        };
        let done = ask("task.search", json!({ "pattern": ".*" })).await;
        assert_eq!(done["found"], 3, "{}", server.folder);

        let usage = ask("task.usage", json!({})).await;
        assert_eq!(usage["files"], 5, "{}", server.folder);

        let mirror = bench.dir.path().join("mirror");
        std::fs::create_dir_all(mirror.join("css")).unwrap();
        std::fs::write(mirror.join("css/style.css"), "body { margin: 0; }\n").unwrap();
        std::fs::write(mirror.join("new.txt"), "new").unwrap();
        let result = ask("task.compare", json!({ "local": mirror })).await;
        let statuses: BTreeMap<_, _> = result["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| (item["path"].as_str().unwrap(), item["status"].as_str().unwrap()))
            .collect();
        assert_eq!(statuses["new.txt"], "local", "{}", server.folder);
        assert_eq!(statuses[".htaccess"], "remote", "{}", server.folder);

        let (dir, disk) = server.work("rights");
        std::fs::write(disk.join("a.txt"), "a").unwrap();
        let rights = bench.call("remote.rights", json!({ "session": session, "path": dir })).await;
        let steps: Vec<_> =
            rights.as_array().unwrap().iter().map(|s| (s["step"].as_str().unwrap(), s["ok"] == true)).collect();
        assert_eq!(
            steps,
            [("list", true), ("read", true), ("create", true), ("rename", true), ("delete", true), ("folder", true)],
            "{}",
            server.folder
        );
        let left = std::fs::read_dir(disk).unwrap().count();
        assert_eq!(left, 1, "{}: the test left something behind", server.folder);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn renaming_never_crushes_another_file() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let root = server.root();
        let args = json!({ "session": session, "from": format!("{root}/logs/access.log"), "to": format!("{root}/public_html/index.html") });
        assert_eq!(bench.try_call("remote.rename", args).await.unwrap_err().code, "exists", "{}", server.folder);
        let args = json!({ "session": session, "path": format!("{root}/.bashrc") });
        assert_eq!(bench.try_call("remote.create", args).await.unwrap_err().code, "exists", "{}", server.folder);
        let args = json!({ "session": session, "path": format!("{root}/a\r\nDELE b") });
        assert_eq!(bench.try_call("remote.mkdir", args).await.unwrap_err().code, "bad_name", "{}", server.folder);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rights_can_be_changed() {
    use std::os::unix::fs::PermissionsExt;
    for server in [VSFTPD, PROFTPD, PUREFTPD, OPENSSH, SCP] {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let path = format!("{}/logs/access.log", server.root());
        let disk = server.disk().join("logs/access.log");
        for mode in [0o600, 0o644] {
            let targets = json!([{ "path": path, "kind": "file" }]);
            let args = json!({ "session": session, "task": "t", "path": "/", "targets": targets, "mode": mode, "reach": "chosen" });
            bench.call("task.rights", args).await;
            assert_eq!(std::fs::metadata(&disk).unwrap().permissions().mode() & 0o777, mode, "{}", server.folder);
        }
    }
}

/// Starts a relay between two servers and returns the finished jobs.
async fn relay(bench: &Bench, from: &str, to: &str, items: Value, into: &str) -> Vec<Value> {
    let args = json!({ "session": to, "source": from, "way": "relay", "items": items, "into": into });
    bench.call("transfer.start", args).await;
    bench.settle().await
}

#[tokio::test(flavor = "multi_thread")]
async fn files_go_from_one_server_to_another() {
    for (from, to) in [(VSFTPD, OPENSSH), (OPENSSH, PUREFTPD), (VSFTPD_TLS, CONSOLE), (CONSOLE, SCP), (SCP, PROFTPD)] {
        let bench = Bench::new();
        bench.call("settings.save", json!({ "settings": { "verify": true } })).await;
        let (source, target) = (bench.connect(from).await, bench.connect(to).await);
        let (dir, disk) = to.work(&format!("relay-{}", from.folder));
        let items = json!([{ "path": format!("{}/backups", from.root()), "kind": "dir" }]);
        for job in relay(&bench, &source, &target, items, &dir).await {
            assert_eq!(job["state"], "done", "{} to {}: {job}", from.folder, to.folder);
        }
        for file in ["site-2025.zip", "2025/photos.tar"] {
            let (a, b) =
                (std::fs::read(from.disk().join("backups").join(file)), std::fs::read(disk.join("backups").join(file)));
            assert!(a.unwrap() == b.unwrap(), "{} to {}: {file}", from.folder, to.folder);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_relay_that_fails_says_so() {
    let bench = Bench::new();
    let (source, target) = (bench.connect(VSFTPD).await, bench.connect(OPENSSH).await);
    let (dir, disk) = OPENSSH.work("relay-fails");
    let jobs = relay(&bench, &source, &target, json!([{ "path": "/not-there.bin", "kind": "file" }]), &dir).await;
    assert_eq!(jobs[0]["state"], "failed", "{}", jobs[0]);
    assert!(std::fs::read_dir(disk).unwrap().flatten().all(|item| item.metadata().unwrap().len() == 0));

    // The same server open twice: a file is never copied onto itself.
    bench.call("session.twin", json!({ "session": source, "as": "twin" })).await;
    let items = json!([{ "path": "/backups/site-2025.zip", "kind": "file" }]);
    let args = json!({ "session": "twin", "source": source, "way": "relay", "items": items, "into": "/backups" });
    assert_eq!(bench.try_call("transfer.start", args).await.unwrap_err().code, "same_place");
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_can_be_undone() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let (dir, disk) = server.work("bin");
        std::fs::write(disk.join("keep.txt"), "keep").unwrap();
        std::fs::create_dir(disk.join("folder")).unwrap();
        std::fs::write(disk.join("folder/.inside"), "inside").unwrap();
        let paths = json!([format!("{dir}/keep.txt"), format!("{dir}/folder")]);
        let moved = match bench.try_call("trash.put", json!({ "session": session, "paths": paths })).await {
            Ok(moved) => moved,
            // The home of the SFTP account is its folder in the lab, everyone else is at the root.
            Err(error) => panic!("{}: {error}", server.folder),
        };
        assert_eq!(std::fs::read_dir(&disk).unwrap().count(), 0, "{}", server.folder);
        bench.call("trash.restore", json!({ "session": session, "items": moved })).await;
        assert_eq!(std::fs::read(disk.join("folder/.inside")).unwrap(), b"inside", "{}", server.folder);

        // A name taken in the meantime is not crushed.
        let moved = bench.call("trash.put", json!({ "session": session, "paths": [format!("{dir}/keep.txt")] })).await;
        std::fs::write(disk.join("keep.txt"), "newer").unwrap();
        let error = bench.try_call("trash.restore", json!({ "session": session, "items": moved })).await.unwrap_err();
        assert_eq!(error.code, "exists", "{}", server.folder);
        assert_eq!(std::fs::read(disk.join("keep.txt")).unwrap(), b"newer");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_copies_and_measures_by_itself() {
    let bench = Bench::new();
    let session = bench.connect(OPENSSH).await;
    let (dir, disk) = OPENSSH.work("copy");
    let whole: Vec<u8> = (0..3_000_000_u32).map(|n| (n % 253) as u8).collect();
    std::fs::write(disk.join("it's a [test].bin"), &whole).unwrap();
    let (from, to) = (format!("{dir}/it's a [test].bin"), format!("{dir}/copy.bin"));
    bench.call("remote.copy", json!({ "session": session, "from": from, "to": to })).await;
    assert!(std::fs::read(disk.join("copy.bin")).unwrap() == whole);
    // An existing file is not replaced by a copy.
    assert!(bench.try_call("remote.copy", json!({ "session": session, "from": from, "to": to })).await.is_err());

    let space = bench.call("remote.space", json!({ "session": session, "path": dir })).await;
    assert!(space["free"].as_u64().unwrap() > 1 << 20 && space["total"].as_u64() > space["free"].as_u64(), "{space}");

    // The content is compared on both sides, even with a difficult name.
    bench.call("settings.save", json!({ "settings": { "verify": true } })).await;
    let items = json!([{ "path": from, "kind": "file" }]);
    bench
        .call(
            "transfer.start",
            json!({ "session": session, "way": "download", "items": items, "into": bench.dir.path() }),
        )
        .await;
    let job = bench.settle().await.remove(0);
    assert_eq!((&job["state"], &job["verified"]), (&json!("done"), &json!(true)), "{job}");
}

#[tokio::test(flavor = "multi_thread")]
async fn rights_reach_what_is_inside() {
    use std::os::unix::fs::PermissionsExt;
    let bench = Bench::new();
    let session = bench.connect(VSFTPD).await;
    let (dir, disk) = VSFTPD.work("reach");
    // Made through the server: an account only changes the rights of what it owns.
    for (action, path) in [("remote.mkdir", "a"), ("remote.mkdir", "a/b"), ("remote.create", "a/b/x.txt")] {
        bench.call(action, json!({ "session": session, "path": format!("{dir}/{path}") })).await;
    }
    let mode = |path: &str| std::fs::metadata(disk.join(path)).unwrap().permissions().mode() & 0o777;
    for (reach, bits, folder, file) in [("files", 0o640, 0o777, 0o640), ("folders", 0o755, 0o755, 0o640)] {
        let targets = json!([{ "path": format!("{dir}/a"), "kind": "dir" }]);
        let args =
            json!({ "session": session, "task": "t", "path": "/", "targets": targets, "mode": bits, "reach": reach });
        let answer = bench.call("task.rights", args).await;
        assert_eq!(answer["failed"], json!([]), "{answer}");
        assert_eq!((mode("a"), mode("a/b"), mode("a/b/x.txt")), (folder, folder, file), "{reach}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_behind_another_one_and_the_ssh_agent() {
    let bench = Bench::new();
    bench.connect(OPENSSH).await;
    // The gate logs in with a key from the agent, then opens the way to the same lab server.
    let agent = std::process::Command::new("ssh-agent").arg("-c").output().unwrap();
    let text = String::from_utf8(agent.stdout).unwrap();
    let word = |name: &str| {
        let line = text.lines().find(|line| line.contains(name)).unwrap();
        line.split_whitespace().nth(2).unwrap().trim_end_matches(';').to_owned()
    };
    let (socket, pid) = (word("SSH_AUTH_SOCK"), word("SSH_AGENT_PID"));
    let key = bench.dir.path().join("key");
    std::fs::copy("/tmp/rivftp-lab/userkey", &key).unwrap();
    std::fs::set_permissions(&key, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    let keygen = ["-p", "-P", "open sesame", "-N", "", "-f"];
    assert!(std::process::Command::new("ssh-keygen").args(keygen).arg(&key).output().unwrap().status.success());
    let add = std::process::Command::new("ssh-add").arg("-q").arg(&key).env("SSH_AUTH_SOCK", &socket).status();
    assert!(add.unwrap().success());
    // SAFETY: no other test reads this variable.
    unsafe { std::env::set_var("SSH_AUTH_SOCK", &socket) };

    let mut gate = OPENSSH.profile();
    gate["name"] = "gate".into();
    gate["keyFile"] = "@agent".into();
    let gate = bench.call("profile.save", json!({ "profile": gate })).await;
    let mut inside = OPENSSH.profile();
    inside["jump"] = gate["profile"]["id"].clone();
    let opened =
        bench.call("session.open", json!({ "session": "in", "profile": inside, "password": "rivlab-pass" })).await;
    assert_eq!(opened["info"]["protocol"], "SFTP");
    assert!(!bench.list("in", &OPENSSH.root()).await.is_empty());
    std::process::Command::new("kill").arg(pid).status().unwrap();

    inside["jump"] = "gone".into();
    let args = json!({ "session": "x", "profile": inside, "password": "rivlab-pass" });
    assert_eq!(bench.try_call("session.open", args).await.unwrap_err().code, "jump_missing");
}

/// Waits for a file to hold this text.
async fn becomes(path: &Path, text: &str) {
    for _ in 0..100 {
        if std::fs::read(path).is_ok_and(|bytes| bytes == text.as_bytes()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{} never became {text:?}", path.display());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_live_folder_sends_what_is_saved() {
    let bench = Bench::new();
    let session = bench.connect(PROFTPD).await;
    let (dir, disk) = PROFTPD.work("live");
    let here = bench.dir.path().join("site");
    std::fs::create_dir_all(here.join("css")).unwrap();
    let id = bench.call("watch.start", json!({ "session": session, "local": here, "remote": dir })).await;
    std::fs::write(here.join("css/a.css"), "one").unwrap();
    becomes(&disk.join("css/a.css"), "one").await;
    std::fs::write(here.join("css/a.css"), "second").unwrap();
    becomes(&disk.join("css/a.css"), "second").await;
    bench.call("watch.stop", json!({ "id": id })).await;
    std::fs::write(here.join("css/a.css"), "third version").unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(std::fs::read(disk.join("css/a.css")).unwrap(), b"second");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_open_in_another_program_comes_back() {
    // SAFETY: only read by this test.
    unsafe { std::env::set_var("RIVFTP_NO_OPEN", "1") };
    let bench = Bench::new();
    let session = bench.connect(PUREFTPD).await;
    let (dir, disk) = PUREFTPD.work("outside");
    std::fs::write(disk.join("page.html"), "old").unwrap();
    let copy = bench.call("file.editOutside", json!({ "session": session, "path": format!("{dir}/page.html") })).await;
    let copy = Path::new(copy.as_str().unwrap());
    assert_eq!(std::fs::read(copy).unwrap(), b"old");
    std::fs::write(copy, "new text").unwrap();
    becomes(&disk.join("page.html"), "new text").await;

    // Someone else changed it: their work is not erased.
    tokio::time::sleep(Duration::from_millis(200)).await;
    std::fs::write(disk.join("page.html"), "from someone else").unwrap();
    std::fs::write(copy, "mine again").unwrap();
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert_eq!(std::fs::read(disk.join("page.html")).unwrap(), b"from someone else");
    let log = bench.log.lock().unwrap();
    let last = log.iter().rev().find(|(name, _)| name == "sentBack").unwrap();
    assert_eq!(last.1["error"]["code"], "changed_on_server");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_speed_limit_is_kept() {
    let bench = Bench::new();
    bench.call("settings.save", json!({ "settings": { "speedLimit": 2 } })).await;
    let session = bench.connect(VSFTPD).await;
    let start = std::time::Instant::now();
    let items = json!([{ "path": "/backups/site-2025.zip", "kind": "file" }]);
    bench
        .call(
            "transfer.start",
            json!({ "session": session, "way": "download", "items": items, "into": bench.dir.path() }),
        )
        .await;
    assert_eq!(bench.settle().await[0]["state"], "done");
    // 3 million bytes at 2 MB per second.
    let took = start.elapsed().as_secs_f64();
    assert!((1.3..3.0).contains(&took), "{took}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_server_can_be_opened_twice() {
    let bench = Bench::new();
    let session = bench.connect(VSFTPD).await;
    bench.call("session.twin", json!({ "session": session, "as": "second" })).await;
    bench.call("session.close", json!({ "session": session })).await;
    assert!(!bench.list("second", "/").await.is_empty());
}

/// The folders of an invented PS4, behind a server that behaves like the ones of the consoles.
const PS4: Server = Server { port: 2107, protocol: "ftp", folder: "ps4" };

impl Bench {
    async fn console(&self) -> String {
        let mut profile = PS4.profile();
        profile["template"] = "console".into();
        profile["parallel"] = 1.into();
        self.call("session.open", json!({ "session": "ps4", "profile": profile, "password": "" })).await;
        "ps4".into()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_console_shows_what_it_leaves_out() {
    let bench = Bench::new();
    let session = bench.console().await;
    // MLSD gives up on these folders, and LIST says nothing of the closed items.
    let root = bench.list(&session, "/").await;
    assert_eq!(names(&root), ["data", "mnt", "system", "system_data", "user"]);
    for (folder, closed) in [("/system", "vsh"), ("/data", ".locked"), ("/mnt", "sandbox"), ("/user", "license")] {
        let list = bench.list(&session, folder).await;
        assert_eq!(list[closed]["hidden"], "closed", "{folder}: {:?}", names(&list));
        assert!(list.len() > 1, "{folder}");
    }
    let rows = bench.call("remote.methods", json!({ "session": session, "path": "/user" })).await;
    let count = |name: &str| rows.as_array().unwrap().iter().find(|row| row["name"] == name).unwrap()["count"].clone();
    assert_eq!((count("LIST"), count("LIST -la"), count("NLST")), (json!(3), Value::Null, json!(4)));
    assert_eq!(count("MLSD"), Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_places_and_the_games_of_a_console() {
    let bench = Bench::new();
    let session = bench.console().await;
    let spots = bench.call("task.spots", json!({ "session": session, "task": "t", "path": "/" })).await;
    let ids: Vec<_> = spots.as_array().unwrap().iter().map(|spot| spot["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["saves", "trophies", "data", "goldhen", "games", "pictures", "databases", "settings", "usb"]);
    assert_eq!((&spots[0]["user"], &spots[0]["path"]), (&json!("Marin"), &json!("/user/home/10aa20bb/savedata")));

    let ask = |path: &str, names: Value| {
        bench.call("console.labels", json!({ "session": session, "path": path, "names": names }))
    };
    let names = ask("/user/app", json!(["CUSA90001", "CUSA90002", "CUSA99999", "app.db"])).await;
    assert_eq!(names, json!({ "CUSA90001": "The Lighthouse Keeper", "CUSA90002": "Paper Boats" }));
    assert_eq!(ask("/user/home", json!(["10aa20bb"])).await, json!({ "10aa20bb": "Marin" }));
    // Kept for the files of this computer and for the next time.
    assert_eq!(bench.call("app.start", json!({})).await["titles"]["CUSA90002"], "Paper Boats");

    let icon = bench.call("console.icon", json!({ "session": session, "id": "CUSA90001" })).await;
    assert!(icon.as_str().unwrap().starts_with("iVBORw0KGgo"), "a PNG");
    let none = bench.call("console.icon", json!({ "session": session, "id": "CUSA99999" })).await;
    assert_eq!(none, Value::Null);

    let sfo = json!({ "session": session, "path": "/system_data/priv/appmeta/CUSA90003/param.sfo" });
    let file = bench.call("file.read", sfo).await;
    assert_eq!(file["fields"][2], json!(["TITLE", "Night Gardens"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_console_has_a_bin_on_each_disk() {
    let bench = Bench::new();
    let session = bench.console().await;
    let (dir, disk) = (String::from("/data/work"), PS4.disk().join("data/work"));
    std::fs::write(disk.join("gone.txt"), "x").unwrap();
    let path = format!("{dir}/gone.txt");
    let moved = bench.call("trash.put", json!({ "session": session, "paths": [path] })).await;
    assert!(moved[0]["to"].as_str().unwrap().starts_with("/data/.rivftp-trash/"), "{moved}");
    assert!(!disk.join("gone.txt").exists());
    bench.call("trash.restore", json!({ "session": session, "items": moved })).await;
    assert!(disk.join("gone.txt").exists());
    // The disks of the system have none, and nothing is tried there.
    let args = json!({ "session": session, "paths": ["/system/common/lib/demo.sprx"] });
    assert_eq!(bench.try_call("trash.put", args).await.unwrap_err().code, "no_trash");
}

#[tokio::test(flavor = "multi_thread")]
async fn looking_for_hidden_items_and_for_words() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let look = |query: Value| {
            let mut args = json!({ "session": session, "task": "t", "path": format!("{}/public_html", server.root()) });
            args.as_object_mut().unwrap().extend(query.as_object().unwrap().clone());
            bench.call("task.search", args)
        };
        assert_eq!(look(json!({ "hidden": true })).await["found"], 3, "{}", server.folder);
        assert_eq!(look(json!({ "inside": "REWRITEengine" })).await["found"], 1, "{}", server.folder);
        assert_eq!(look(json!({ "inside": "margin", "pattern": "*.php" })).await["found"], 0, "{}", server.folder);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_weight_and_the_fingerprint_of_files() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let root = server.root();
        let targets = json!([{ "path": format!("{root}/public_html"), "kind": "dir" }]);
        let args = json!({ "session": session, "task": "t", "path": "/", "targets": targets });
        let weight = bench.call("task.measure", args).await;
        assert_eq!((&weight["files"], &weight["folders"]), (&json!(5), &json!(3)), "{}", server.folder);
        let path = format!("{root}/.env");
        let hash = bench.call("task.fingerprint", json!({ "session": session, "task": "t", "path": path })).await;
        let here = bench.call("local.fingerprint", json!({ "path": server.disk().join(".env") })).await;
        assert_eq!(hash, here, "{}", server.folder);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_works_on_every_server() {
    for server in ALL {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let (dir, disk) = server.work("copy");
        std::fs::write(disk.join("a.bin"), vec![7; 300_000]).unwrap();
        let args = json!({ "session": session, "from": format!("{dir}/a.bin"), "to": format!("{dir}/b.bin") });
        bench.call("remote.copy", args.clone()).await;
        assert_eq!(std::fs::read(disk.join("b.bin")).unwrap(), vec![7; 300_000], "{}", server.folder);
        assert_eq!(bench.try_call("remote.copy", args).await.unwrap_err().code, "exists", "{}", server.folder);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_was_used_can_still_be_changed() {
    let bench = Bench::new();
    let mut profile = PUREFTPD.profile();
    profile["name"] = "Mine".into();
    let saved = bench.call("profile.save", json!({ "profile": profile })).await["profile"].clone();
    let mut changed = saved.clone();
    // What a browser gives for "now".
    changed["lastUsed"] = json!(1_798_299_422.865);
    changed["bookmarks"] = json!(["/public_html"]);
    let answer = bench.call("profile.save", json!({ "profile": changed })).await;
    assert_eq!(answer["profile"]["lastUsed"], 1_798_299_422);
    assert_eq!(answer["profile"]["bookmarks"], json!(["/public_html"]));
}

/// A small site, made through the server so that its account owns everything.
async fn small_site(bench: &Bench, session: &str, dir: &str, files: &[(&str, &str)]) {
    for (path, text) in files {
        let mut folder = dir.to_owned();
        let parts: Vec<&str> = path.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            folder = format!("{folder}/{part}");
            bench.try_call("remote.mkdir", json!({ "session": session, "path": folder })).await.ok();
        }
        use base64::Engine;
        let base64 = base64::engine::general_purpose::STANDARD.encode(text);
        bench.call("clip.save", json!({ "session": session, "path": format!("{dir}/{path}"), "base64": base64 })).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_photo_tells_what_changed() {
    let bench = Bench::new();
    for server in [VSFTPD, OPENSSH, SCP] {
        let session = bench.connect(server).await;
        let (dir, _) = server.work("photo");
        small_site(&bench, &session, &dir, &[("index.html", "one"), ("img/a.png", "a"), ("old/b.txt", "b")]).await;
        let args = json!({ "session": session, "task": "t", "path": dir });
        let photo = bench.call("task.photo", args).await;
        assert_eq!((&photo["files"], &photo["folders"], &photo["size"]), (&json!(3), &json!(2), &json!(5)), "{photo}");
        assert_eq!(bench.call("photo.list", json!({ "session": session })).await, json!([photo]));

        let gone = json!([{ "path": format!("{dir}/old"), "kind": "dir" }]);
        bench.call("task.delete", json!({ "session": session, "task": "t", "path": dir, "targets": gone })).await;
        let write = json!({ "session": session, "path": format!("{dir}/index.html"), "text": "longer", "encoding": "utf-8", "crlf": false, "force": true });
        bench.call("file.write", write).await;
        small_site(&bench, &session, &dir, &[("new/c.txt", "c")]).await;

        let args = json!({ "session": session, "task": "t", "path": dir, "id": photo["id"] });
        let found = bench.call("task.changes", args).await;
        let paths =
            |name: &str| found[name].as_array().unwrap().iter().map(|item| item["path"].clone()).collect::<Vec<_>>();
        assert_eq!(paths("added"), [format!("{dir}/new")], "{found}");
        assert_eq!(paths("changed"), [format!("{dir}/index.html")], "{found}");
        assert_eq!(paths("gone"), [format!("{dir}/old")], "{found}");
        bench.call("photo.delete", json!({ "session": session, "id": photo["id"] })).await;
        assert_eq!(bench.call("photo.list", json!({ "session": session })).await, json!([]));
        bench.call("session.close", json!({ "session": session })).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn recent_files_twins_and_the_check_up() {
    let bench = Bench::new();
    for server in [VSFTPD, OPENSSH, SCP] {
        let session = bench.connect(server).await;
        let (dir, disk) = server.work("insight");
        let files = [
            ("a.txt", "same words"),
            ("copy/a.txt", "same words"),
            ("b.txt", "same w0rds"),
            (".env", "KEY=1"),
            ("dump.sql", "x"),
        ];
        small_site(&bench, &session, &dir, &files).await;
        std::fs::File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(disk.join("ancient.txt"))
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
            .unwrap();

        let task = |name: &'static str, more: Value| {
            let mut args = json!({ "session": session, "task": "t", "path": dir });
            args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            bench.call(name, args)
        };
        let recent = task("task.recent", json!({ "since": rivftp_core::time::now() - 3 * 86_400 })).await;
        assert_eq!(recent["count"], 5, "{recent}");
        let twins = task("task.twins", json!({})).await;
        assert_eq!(twins["wasted"], 10, "{twins}");
        assert_eq!(twins["groups"][0]["items"].as_array().unwrap().len(), 2);
        assert_eq!(twins["groups"][0]["sure"], true);
        // Both have the same name: in the bin, one must not take the place of the other.
        let paths = [format!("{dir}/a.txt"), format!("{dir}/copy/a.txt")];
        let moved = bench.call("trash.put", json!({ "session": session, "paths": paths })).await;
        assert!(!disk.join("a.txt").exists() && !disk.join("copy/a.txt").exists());
        bench.call("trash.restore", json!({ "session": session, "items": moved })).await;
        assert!(disk.join("a.txt").exists() && disk.join("copy/a.txt").exists());
        let health = task("task.health", json!({})).await;
        assert_eq!(health["found"]["secrets"]["items"][0]["entry"]["name"], ".env", "{health}");
        assert_eq!(health["found"]["databases"]["count"], 1);
        assert_eq!(health["files"], 6);
        bench.call("session.close", json!({ "session": session })).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_zip_leaves_and_arrives_in_one_piece() {
    let bench = Bench::new();
    for server in [VSFTPD, OPENSSH, SCP] {
        let session = bench.connect(server).await;
        let (dir, disk) = server.work("zip");
        small_site(&bench, &session, &dir, &[("site/é.txt", "accent"), ("site/in/b.txt", "deep"), ("c.txt", "c")])
            .await;
        let targets = json!([{ "path": format!("{dir}/site"), "kind": "dir" }, { "path": format!("{dir}/c.txt"), "kind": "file" }]);
        let args = json!({ "session": session, "task": "t", "path": dir, "targets": targets, "into": bench.dir.path(), "name": "all.zip" });
        let packed = bench.call("task.pack", args).await;
        assert_eq!(packed["files"], 3, "{packed}");
        let zip = bench.dir.path().join(packed["name"].as_str().unwrap());

        // Opened here, then sent back and opened on the server.
        let here = bench.call("local.unpack", json!({ "path": zip })).await;
        let folder = bench.dir.path().join(here["name"].as_str().unwrap());
        assert_eq!(std::fs::read_to_string(folder.join("site/é.txt")).unwrap(), "accent");
        let items = json!([{ "path": zip, "kind": "file" }]);
        bench.call("transfer.start", json!({ "session": session, "way": "upload", "items": items, "into": dir })).await;
        bench.settle().await;
        let path = format!("{dir}/{}", zip.file_name().unwrap().to_string_lossy());
        let there = bench.call("task.unpack", json!({ "session": session, "task": "t", "path": path })).await;
        assert_eq!((&there["files"], &there["refused"]), (&json!(3), &json!(0)), "{there}");
        let root = disk.join(there["name"].as_str().unwrap());
        assert_eq!(std::fs::read_to_string(root.join("site/in/b.txt")).unwrap(), "deep");
        assert_eq!(std::fs::read_to_string(root.join("site/é.txt")).unwrap(), "accent");
        bench.call("session.close", json!({ "session": session })).await;
        std::fs::remove_file(zip).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_growing_file_is_followed() {
    let bench = Bench::new();
    let session = bench.connect(VSFTPD).await;
    let (dir, disk) = VSFTPD.work("follow");
    small_site(&bench, &session, &dir, &[("log.txt", "first\n")]).await;
    let app = bench.app.clone();
    let args = json!({ "session": session, "task": "live", "path": format!("{dir}/log.txt") });
    let running = tokio::spawn(async move { app.call("task.follow", args).await });
    let told = |bench: &Bench| {
        let events = bench.log.lock().unwrap();
        let news = events.iter().filter(|(name, data)| name == "task" && data["task"] == "live");
        news.filter_map(|(_, data)| data["text"].as_str().map(str::to_owned)).collect::<String>()
    };
    for words in ["first\n", "first\nsecond é\n"] {
        for _ in 0..100 {
            if told(&bench) == words {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert_eq!(told(&bench), words);
        use std::io::Write;
        std::fs::File::options()
            .append(true)
            .open(disk.join("log.txt"))
            .unwrap()
            .write_all("second é\n".as_bytes())
            .ok();
    }
    bench.call("task.cancel", json!({ "task": "live" })).await;
    assert!(running.await.unwrap().is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn junk_stays_behind_unless_it_was_chosen() {
    let bench = Bench::new();
    let session = bench.connect(OPENSSH).await;
    let (dir, disk) = OPENSSH.work("junk");
    let folder = bench.dir.path().join("photos");
    std::fs::create_dir(&folder).unwrap();
    for name in ["a.jpg", "Thumbs.db", ".DS_Store"] {
        std::fs::write(folder.join(name), "x").unwrap();
    }
    bench.call("settings.save", json!({ "settings": { "skipJunk": true } })).await;
    let send = |path: std::path::PathBuf, kind: &'static str| {
        let args =
            json!({ "session": session, "way": "upload", "items": [{ "path": path, "kind": kind }], "into": dir });
        bench.call("transfer.start", args)
    };
    assert_eq!(send(folder.clone(), "dir").await, 1);
    assert_eq!(send(folder.join("Thumbs.db"), "file").await, 1);
    bench.settle().await;
    assert!(
        disk.join("photos/a.jpg").exists()
            && !disk.join("photos/Thumbs.db").exists()
            && disk.join("Thumbs.db").exists()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ssh_without_sftp_still_works() {
    let bench = Bench::new();
    let (dir, disk) = SCP.work("router");
    // The person chose SFTP, which this server does not have.
    let mut profile = SCP.profile();
    profile["protocol"] = "sftp".into();
    let args = json!({ "session": "scp", "profile": profile, "password": "rivlab-pass" });
    let error = bench.try_call("session.open", args.clone()).await.unwrap_err();
    let trust = json!({ "address": "127.0.0.1:2108", "fingerprint": error.detail["fingerprint"] });
    bench.call("trust.add", trust).await;
    let opened = bench.call("session.open", args).await;
    assert_eq!(opened["info"]["protocol"], "SCP", "{opened}");

    // Names that mean something to a shell stay names.
    let odd = "a 'b' $(touch bad) ; é.txt";
    small_site(&bench, "scp", &dir, &[(odd, "one"), ("sub/two.txt", "two")]).await;
    assert_eq!(std::fs::read_to_string(disk.join(odd)).unwrap(), "one");
    assert!(!disk.join("bad").exists());
    // The rights of a file that is sent are the ones that the server gives to any new file.
    use std::os::unix::fs::PermissionsExt;
    let mode = |name: &str| std::fs::metadata(disk.join(name)).unwrap().permissions().mode() & 0o777;
    std::fs::write(bench.dir.path().join("sent"), "sent").unwrap();
    let items = json!([{ "path": bench.dir.path().join("sent"), "kind": "file" }]);
    bench.call("transfer.start", json!({ "session": "scp", "way": "upload", "items": items, "into": dir })).await;
    assert_eq!(bench.settle().await[0]["state"], "done");
    bench.call("remote.raw", json!({ "session": "scp", "path": dir, "line": "touch usual" })).await;
    assert_eq!(mode("sent"), mode("usual"));
    for name in ["sent", "usual"] {
        std::fs::remove_file(disk.join(name)).unwrap();
    }
    let list = bench.list("scp", &dir).await;
    assert_eq!(names(&list), [odd, "sub"]);
    bench
        .call("remote.copy", json!({ "session": "scp", "from": format!("{dir}/{odd}"), "to": format!("{dir}/c") }))
        .await;
    assert_eq!(std::fs::read_to_string(disk.join("c")).unwrap(), "one");
    let space = bench.call("remote.space", json!({ "session": "scp", "path": dir })).await;
    assert!(space["free"].as_u64().unwrap() > 0 && space["total"].as_u64() > space["free"].as_u64());
    let answer = bench.call("remote.raw", json!({ "session": "scp", "path": dir, "line": "ls | wc -l" })).await;
    assert_eq!(answer["text"].as_str().unwrap().trim(), "3", "{answer}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_can_be_locked_against_changes() {
    let bench = Bench::new();
    let session = bench.connect(VSFTPD).await;
    let (dir, disk) = VSFTPD.work("lock");
    std::fs::write(disk.join("a.txt"), "a").unwrap();
    std::fs::write(bench.dir.path().join("b.txt"), "b").unwrap();
    let lock = |on: bool| bench.call("session.readOnly", json!({ "session": session, "on": on }));
    lock(true).await;
    let up = json!([{ "path": bench.dir.path().join("b.txt"), "kind": "file" }]);
    for (name, args) in [
        ("remote.mkdir", json!({ "path": format!("{dir}/x") })),
        ("trash.put", json!({ "paths": [format!("{dir}/a.txt")] })),
        ("transfer.start", json!({ "way": "upload", "items": up, "into": dir })),
        ("file.write", json!({ "path": format!("{dir}/a.txt"), "text": "x" })),
    ] {
        let mut args = args;
        args["session"] = session.as_str().into();
        assert_eq!(bench.try_call(name, args).await.unwrap_err().code, "read_only", "{name}");
    }
    let down = json!([{ "path": format!("{dir}/a.txt"), "kind": "file", "size": 1 }]);
    let args = json!({ "session": session, "way": "download", "items": down, "into": bench.dir.path() });
    bench.call("transfer.start", args).await;
    assert_eq!(bench.settle().await[0]["state"], "done");
    lock(false).await;
    bench.call("remote.mkdir", json!({ "session": session, "path": format!("{dir}/x") })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_speed_of_a_server_is_measured_without_a_trace() {
    let bench = Bench::new();
    for server in [VSFTPD, SCP] {
        let session = bench.connect(server).await;
        let (dir, disk) = server.work("speed");
        let speed = bench.call("task.speed", json!({ "session": session, "task": "t", "path": dir })).await;
        assert!(speed["up"].as_u64().unwrap() > 100_000 && speed["down"].as_u64().unwrap() > 100_000, "{speed}");
        assert_eq!(std::fs::read_dir(disk).unwrap().count(), 0);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn names_can_be_left_behind_and_room_is_checked_first() {
    let bench = Bench::new();
    let session = bench.connect(OPENSSH).await;
    let (dir, disk) = OPENSSH.work("skip");
    let site = bench.dir.path().join("site");
    std::fs::create_dir_all(site.join("node_modules/a")).unwrap();
    for name in ["index.html", "logo.PSD", "node_modules/a/b.js"] {
        std::fs::write(site.join(name), "x").unwrap();
    }
    bench.call("settings.save", json!({ "settings": { "skipNames": "*.psd, node_modules" } })).await;
    let up = json!({ "session": session, "way": "upload", "items": [{ "path": site, "kind": "dir" }], "into": dir });
    assert_eq!(bench.call("transfer.start", up).await, 1);
    bench.settle().await;
    assert!(disk.join("site/index.html").exists() && !disk.join("site/node_modules").exists());

    let huge = json!([{ "path": format!("{dir}/site/index.html"), "kind": "file", "size": 1_u64 << 60 }]);
    let down = json!({ "session": session, "way": "download", "items": huge, "into": bench.dir.path() });
    let error = bench.try_call("transfer.start", down).await.unwrap_err();
    assert_eq!((error.code, &error.detail["need"]), ("no_room", &json!(1_u64 << 60)));
}

#[tokio::test(flavor = "multi_thread")]
async fn unfinished_transfers_are_found_again_after_a_restart() {
    let mut bench = Bench::new();
    let (dir, disk) = PUREFTPD.work("restart");
    let whole: Vec<u8> = (0..60_000_000_u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    std::fs::write(disk.join("huge.bin"), &whole).unwrap();
    let mut profile = PUREFTPD.profile();
    profile["name"] = "Pure".into();
    profile["savePassword"] = false.into();
    let saved = bench.call("profile.save", json!({ "profile": profile })).await["profile"].clone();
    let open = json!({ "session": "p", "profile": saved, "password": "rivlab-pass" });
    bench.call("session.open", open.clone()).await;
    let items = json!([{ "path": format!("{dir}/huge.bin"), "kind": "file", "size": whole.len() }]);
    let args = json!({ "session": "p", "way": "download", "items": items, "into": bench.dir.path() });
    bench.call("transfer.start", args).await;
    let here = bench.dir.path().join("huge.bin");
    while std::fs::metadata(&here).map_or(0, |info| info.len()) < 1_000_000 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    bench.call("transfer.pause", json!({ "ids": [1] })).await;
    bench.app.shut_down().await;

    let log = Arc::default();
    bench.app = App::new(bench.dir.path().join("data"), Arc::new(|_: &str, _: Value| {}));
    bench.log = log;
    let left = bench.call("memo.load", json!({ "name": "left" })).await;
    assert_eq!((&left[0]["choice"], &left[0]["profile"]), (&json!("resume"), &saved["id"]), "{left}");
    bench.call("session.open", open).await;
    let items = json!([{ "path": left[0]["remote"], "kind": "file", "size": left[0]["size"] }]);
    let args =
        json!({ "session": "p", "way": "download", "items": items, "into": bench.dir.path(), "choice": "resume" });
    bench.call("transfer.start", args).await;
    assert_eq!(bench.settle().await[0]["state"], "done");
    assert!(std::fs::read(here).unwrap() == whole);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transfer_can_go_first() {
    let bench = Bench::new();
    let mut profile = PUREFTPD.profile();
    profile["parallel"] = 1.into();
    let (dir, disk) = PUREFTPD.work("first");
    for name in ["a", "b", "c", "d"] {
        std::fs::write(disk.join(name), vec![1; 6_000_000]).unwrap();
    }
    bench.call("settings.save", json!({ "settings": { "speedLimit": 40 } })).await;
    bench
        .call(
            "session.open",
            json!({ "session": "p", "profile": profile, "password": "rivlab-pass", "allowPlain": true }),
        )
        .await;
    let items: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| json!({ "path": format!("{dir}/{name}"), "kind": "file", "size": 6_000_000 }))
        .collect();
    let args = json!({ "session": "p", "way": "download", "items": items, "into": bench.dir.path() });
    bench.call("transfer.start", args).await;
    bench.call("transfer.first", json!({ "ids": [4] })).await;
    bench.settle().await;
    let order: Vec<_> = bench.sent("p").into_iter().filter(|line| line.starts_with("RETR")).collect();
    let at = |name: &str| order.iter().position(|line| line.ends_with(name)).unwrap();
    assert!(at("/d") < 2, "{order:?}");
}
