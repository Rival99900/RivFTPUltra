//! FTP servers with bad manners, as many homebrew consoles run: the file arrives whole, and then
//! the end of the conversation goes wrong. A file that is here must not be called a failure.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rivftp_core::App;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Manner {
    /// Hangs up instead of saying that the transfer is complete.
    HangsUp,
    /// Says that the transfer was interrupted, although everything went through.
    Complains,
    /// Announces another size than the one of the file it sends.
    WrongSize,
    /// The first file is cut in the middle, and the server says that all is well.
    CutsOnce,
}

const TEXT: &[u8] = b"the save of a long game, whole and unharmed";

async fn answer(client: TcpStream, manner: Manner, got: Arc<std::sync::Mutex<Vec<u8>>>) -> std::io::Result<()> {
    let mut client = BufReader::new(client);
    let mut data: Option<TcpListener> = None;
    let mut line = String::new();
    client.write_all(b"220 rough\r\n").await?;
    loop {
        line.clear();
        if client.read_line(&mut line).await? == 0 {
            return Ok(());
        }
        let (verb, rest) = line.trim_end().split_once(' ').unwrap_or((line.trim_end(), ""));
        let sent = got.lock().unwrap().clone();
        let text = match verb {
            "USER" => "331 name".into(),
            "PASS" => "230 in".into(),
            // No REST: this server cannot continue a file.
            "FEAT" => "211-Features\r\n SIZE\r\n211 End".into(),
            "PWD" => "257 \"/\"".into(),
            "CWD" if rest.contains('.') => "550 not a folder".into(),
            "SIZE" if rest == "/up.txt" && sent.is_empty() => "550 no such file".into(),
            "SIZE" if rest == "/up.txt" => format!("213 {}", sent.len()),
            "SIZE" if manner == Manner::WrongSize => "213 9000".into(),
            "SIZE" => format!("213 {}", TEXT.len()),
            "MDTM" | "EPSV" | "STAT" | "AUTH" => "502 no".into(),
            "PASV" => {
                let listener = TcpListener::bind("127.0.0.1:0").await?;
                let port = listener.local_addr()?.port();
                data = Some(listener);
                format!("227 Entering Passive Mode (127,0,0,1,{},{})", port >> 8, port & 255)
            }
            "RETR" | "STOR" | "LIST" => {
                client.write_all(b"150 here\r\n").await?;
                let mut other = data.take().unwrap().accept().await?.0;
                if verb == "STOR" {
                    let mut all = Vec::new();
                    other.read_to_end(&mut all).await?;
                    *got.lock().unwrap() = all;
                } else if verb == "RETR" {
                    let cut = manner == Manner::CutsOnce && sent.is_empty();
                    other.write_all(if cut { &TEXT[..9] } else { TEXT }).await?;
                    if cut {
                        got.lock().unwrap().push(1);
                    }
                }
                drop(other);
                match manner {
                    _ if verb == "LIST" => "226 done".into(),
                    Manner::HangsUp => return Ok(()),
                    Manner::Complains => "426 connection closed".into(),
                    _ => "226 done".into(),
                }
            }
            _ => "200 ok".to_owned(),
        };
        client.write_all(format!("{text}\r\n").as_bytes()).await?;
    }
}

struct Rough {
    app: Arc<App>,
    dir: tempfile::TempDir,
    got: Arc<std::sync::Mutex<Vec<u8>>>,
}

async fn meet(manner: Manner) -> Rough {
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = door.local_addr().unwrap().port();
    let got: Arc<std::sync::Mutex<Vec<u8>>> = Arc::default();
    let shared = got.clone();
    tokio::spawn(async move {
        while let Ok((client, _)) = door.accept().await {
            tokio::spawn(answer(client, manner, shared.clone()));
        }
    });
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Downloads")).unwrap();
    let app = App::new(dir.path().join("data"), Arc::new(|_: &str, _: Value| {}));
    let profile = json!({ "host": "127.0.0.1", "port": port, "protocol": "ftp", "template": "console", "user": "a" });
    app.call("session.open", json!({ "session": "s", "profile": profile, "password": "b" })).await.unwrap();
    Rough { app, dir, got }
}

impl Rough {
    async fn carry(&self, way: &str, path: &Path, into: &str, choice: &str) -> Value {
        let size = TEXT.len();
        let items = json!([{ "path": path, "kind": "file", "size": size }]);
        let args = json!({ "session": "s", "way": way, "items": items, "into": into, "choice": choice });
        self.app.call("transfer.start", args).await.unwrap();
        for _ in 0..400 {
            let start = self.app.call("app.start", json!({})).await.unwrap();
            let job = start["transfers"].as_array().unwrap().last().unwrap().clone();
            if !matches!(job["state"].as_str(), Some("waiting" | "running")) {
                return job;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("never ended");
    }

    fn here(&self) -> Vec<String> {
        let list = std::fs::read_dir(self.dir.path().join("Downloads")).unwrap();
        list.map(|item| item.unwrap().file_name().into_string().unwrap()).collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_arrived_is_not_a_failure() {
    for manner in [Manner::HangsUp, Manner::Complains, Manner::WrongSize, Manner::CutsOnce] {
        let rough = meet(manner).await;
        let downloads = rough.dir.path().join("Downloads");
        let into = downloads.to_str().unwrap();
        let job = rough.carry("download", Path::new("/save.dat"), into, "ask").await;
        assert_eq!(job["state"], "done", "{manner:?}: {job}");
        // Its own name, and nothing else next to it.
        assert_eq!(rough.here(), ["save.dat"], "{manner:?}");
        assert_eq!(std::fs::read(downloads.join("save.dat")).unwrap(), TEXT, "{manner:?}");

        // The same over an older file.
        std::fs::write(downloads.join("save.dat"), "old").unwrap();
        let job = rough.carry("download", Path::new("/save.dat"), into, "replace").await;
        assert_eq!(job["state"], "done", "{manner:?}: {job}");
        assert_eq!(rough.here(), ["save.dat"], "{manner:?}");
        assert_eq!(std::fs::read(downloads.join("save.dat")).unwrap(), TEXT, "{manner:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_was_sent_is_not_a_failure() {
    for manner in [Manner::HangsUp, Manner::Complains] {
        let rough = meet(manner).await;
        let file = rough.dir.path().join("Downloads/up.txt");
        std::fs::write(&file, TEXT).unwrap();
        let job = rough.carry("upload", &file, "/", "ask").await;
        assert_eq!(job["state"], "done", "{manner:?}: {job}");
        assert_eq!(*rough.got.lock().unwrap(), TEXT);
    }
}
