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
const CONSOLE: Server = Server { port: 2106, protocol: "ftp", folder: "console" };
const ALL: [Server; 6] = [VSFTPD, VSFTPD_TLS, PROFTPD, PUREFTPD, OPENSSH, CONSOLE];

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

    /// SFTP is not locked in the demo folder, the FTP servers are.
    fn root(&self) -> String {
        if self.protocol == "sftp" { self.disk().display().to_string() } else { String::new() }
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
    for server in [VSFTPD, VSFTPD_TLS, PROFTPD, PUREFTPD, OPENSSH] {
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
        assert!(!here.join("backups/site-2025.zip.rivpart").exists());

        // Back up to the server under another name, with an empty file and a deep folder.
        let up = bench.dir.path().join(format!("up-{}", server.port));
        std::fs::create_dir_all(up.join("deep/er")).unwrap();
        std::fs::write(up.join("deep/er/.hidden"), b"dot").unwrap();
        std::fs::write(up.join("empty"), b"").unwrap();
        std::fs::copy(here.join("backups/site-2025.zip"), up.join("big.bin")).unwrap();
        let items = json!([{ "path": up, "kind": "dir" }]);
        let into = format!("{}/public_html", server.root());
        bench.call("transfer.clear", json!({})).await;
        bench
            .call("transfer.start", json!({ "session": session, "way": "upload", "items": items, "into": into }))
            .await;
        for job in bench.settle().await {
            assert_eq!(job["state"], "done", "{}: {job}", server.folder);
        }
        let there = server.disk().join("public_html").join(up.file_name().unwrap());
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
        if server.protocol != "sftp" {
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
        let start = |choice: &str| {
            let items = json!([{ "path": bench.dir.path().join(&name), "kind": "file" }]);
            let into = format!("{}/logs", server.root());
            bench.call(
                "transfer.start",
                json!({ "session": session, "way": "upload", "items": items, "into": into, "choice": choice }),
            )
        };
        start("replace").await;
        bench.settle().await;
        let there = server.disk().join("logs").join(&name);
        std::fs::File::options().write(true).open(&there).unwrap().set_len(400_001).unwrap();
        bench.call("transfer.clear", json!({})).await;
        start("resume").await;
        assert_eq!(bench.settle().await[0]["state"], "done", "{}", server.folder);
        assert!(std::fs::read(&there).unwrap() == whole, "{}", server.folder);
        std::fs::remove_file(there).unwrap();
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
    let big = PUREFTPD.disk().join("backups/huge.bin");
    let whole: Vec<u8> = (0..120_000_000_u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    std::fs::write(&big, &whole).unwrap();
    let items = json!([{ "path": "/backups/huge.bin", "kind": "file", "size": whole.len() }]);
    bench
        .call(
            "transfer.start",
            json!({ "session": session, "way": "download", "items": &items, "into": bench.dir.path() }),
        )
        .await;
    let part = bench.dir.path().join("huge.bin.rivpart");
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
    let up = bench.dir.path().join("many");
    std::fs::create_dir(&up).unwrap();
    for n in 0..60 {
        std::fs::write(up.join(format!("{n}.txt")), format!("file {n}")).unwrap();
    }
    let items = json!([{ "path": up, "kind": "dir" }]);
    bench.call("transfer.start", json!({ "session": session, "way": "upload", "items": items, "into": "/" })).await;
    let jobs = bench.settle().await;
    assert_eq!(jobs.len(), 60);
    for job in jobs {
        assert_eq!(job["state"], "done", "{job}");
    }
    let targets = json!([{ "path": "/many", "kind": "dir" }]);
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
    for server in [VSFTPD, PUREFTPD, PROFTPD] {
        let args = json!({ "session": "s", "profile": server.profile(), "password": "nope" });
        assert_eq!(bench.try_call("session.open", args).await.unwrap_err().code, "login", "{}", server.folder);
    }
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
    for server in [PROFTPD, OPENSSH] {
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

        let rights = bench.call("remote.rights", json!({ "session": session, "path": root })).await;
        let steps: Vec<_> =
            rights.as_array().unwrap().iter().map(|s| (s["step"].as_str().unwrap(), s["ok"] == true)).collect();
        assert_eq!(
            steps,
            [("list", true), ("read", true), ("create", true), ("rename", true), ("delete", true), ("folder", true)],
            "{}",
            server.folder
        );
        let left = std::fs::read_dir(server.disk().join("public_html"))
            .unwrap()
            .flatten()
            .filter(|item| item.file_name().to_string_lossy().contains("rivftp-test"))
            .count();
        assert_eq!(left, 0, "{}: the test left something behind", server.folder);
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
    for server in [VSFTPD, PROFTPD, PUREFTPD, OPENSSH] {
        let bench = Bench::new();
        let session = bench.connect(server).await;
        let path = format!("{}/logs/access.log", server.root());
        let disk = server.disk().join("logs/access.log");
        for mode in [0o600, 0o644] {
            bench.call("remote.chmod", json!({ "session": session, "paths": [path], "mode": mode })).await;
            assert_eq!(std::fs::metadata(&disk).unwrap().permissions().mode() & 0o777, mode, "{}", server.folder);
        }
    }
}
