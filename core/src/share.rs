//! From one device to another with a QR code: a page on the home network, for the files that were
//! chosen and nothing else, until the window closes.
//!
//! The address holds 128 random bits, so it cannot be guessed. Nothing leaves the home network:
//! only the private address of this computer listens.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::error::{Error, Result};
use crate::local::{free_name, safe_name};
use crate::model::join;
use crate::remote::Progress;
use crate::session::Session;

/// How long a phone may stay silent.
const PATIENCE: Duration = Duration::from_secs(60);

/// Where a shared file is.
#[derive(Clone)]
pub enum Place {
    Here(PathBuf),
    There(Arc<Session>, String),
}

pub struct Offer {
    pub files: Vec<(String, u64, Place)>,
    /// The folder that receives what the phone sends.
    pub into: Option<Place>,
    /// The words of the page: this file knows no language.
    pub words: Value,
}

struct Desk {
    offer: Offer,
    token: String,
    host: String,
    tell: Box<dyn Fn(Value) + Send + Sync>,
    /// Two files with the same name must not meet.
    arriving: tokio::sync::Mutex<()>,
}

/// The address of this computer on the home network. The one that leads to the internet first.
pub fn my_address() -> Result<Ipv4Addr> {
    let outside = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
        // Nothing is sent: this only asks the system which way it would go.
        socket.connect("192.0.2.1:9")?;
        socket.local_addr()
    });
    if let Ok(IpAddr::V4(ip)) = outside.map(|address| address.ip())
        && ip.is_private()
    {
        return Ok(ip);
    }
    let all = if_addrs::get_if_addrs().unwrap_or_default();
    all.iter()
        .find_map(|item| match item.ip() {
            IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        })
        .ok_or_else(|| Error::new("no_network", ""))
}

/// The rows of a QR code, `1` for a dark square.
fn squares(text: &str) -> Result<Vec<String>> {
    let code = qrcode::QrCode::new(text).map_err(|error| Error::new("system", error.to_string()))?;
    let dark: Vec<bool> = code.to_colors().into_iter().map(|color| color == qrcode::Color::Dark).collect();
    Ok(dark.chunks(code.width()).map(|row| row.iter().map(|dark| if *dark { '1' } else { '0' }).collect()).collect())
}

/// Opens the page. It closes with `stop`.
pub async fn open(
    offer: Offer,
    ip: Ipv4Addr,
    stop: CancellationToken,
    tell: impl Fn(Value) + Send + Sync + 'static,
) -> Result<Value> {
    let door = TcpListener::bind(SocketAddr::from((ip, 0))).await?;
    let host = door.local_addr()?.to_string();
    let mut secret = [0_u8; 16];
    getrandom::fill(&mut secret).map_err(|error| Error::new("system", error.to_string()))?;
    let token: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
    let url = format!("http://{host}/{token}/");
    let code = squares(&url)?;
    let desk = Arc::new(Desk { offer, token, host, tell: Box::new(tell), arriving: Default::default() });
    let seats = Arc::new(Semaphore::new(12));
    tokio::spawn(async move {
        loop {
            let client = tokio::select! {
                () = stop.cancelled() => return,
                client = door.accept() => client,
            };
            let Ok((client, _)) = client else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let Ok(seat) = seats.clone().try_acquire_owned() else { continue };
            let (desk, stop) = (desk.clone(), stop.clone());
            tokio::spawn(async move {
                tokio::select! {
                    () = stop.cancelled() => {}
                    _ = serve(client, &desk) => {}
                }
                drop(seat);
            });
        }
    });
    Ok(json!({ "url": url, "code": code }))
}

struct Asked {
    method: String,
    path: String,
    length: Option<u64>,
}

async fn asked(from: &mut BufReader<TcpStream>, host: &str) -> Option<Asked> {
    let mut lines = Vec::new();
    let mut size = 0;
    loop {
        let mut line = String::new();
        let mut short = (&mut *from).take(8 << 10);
        let count = tokio::time::timeout(PATIENCE, short.read_line(&mut line)).await.ok()?.ok()?;
        size += count;
        if count == 0 || size > 32 << 10 || !line.ends_with('\n') {
            return None;
        }
        if line.trim().is_empty() {
            break;
        }
        lines.push(line.trim_end().to_owned());
    }
    let mut first = lines.first()?.split(' ');
    let (method, path) = (first.next()?.to_owned(), first.next()?.to_owned());
    let header = |name: &str| {
        lines.iter().skip(1).find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim().to_owned())
        })
    };
    // A site that points its own name at this computer is not let in.
    (header("host")? == host).then_some(())?;
    Some(Asked { method, path, length: header("content-length").and_then(|text| text.parse().ok()) })
}

async fn serve(client: TcpStream, desk: &Desk) -> std::io::Result<()> {
    client.set_nodelay(true).ok();
    let mut client = BufReader::new(client);
    let Some(asked) = asked(&mut client, &desk.host).await else {
        return answer(client.get_mut(), "400 Bad Request", "text/plain", b"").await;
    };
    let rest = asked.path.strip_prefix('/').and_then(|path| path.strip_prefix(desk.token.as_str()));
    let Some(rest) = rest.and_then(|rest| rest.strip_prefix('/')) else {
        // The same words whether the page exists or not.
        return answer(client.get_mut(), "404 Not Found", "text/plain", b"").await;
    };
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    match (asked.method.as_str(), path) {
        ("GET", "") => {
            (desk.tell)(json!({ "step": "seen" }));
            answer(client.get_mut(), "200 OK", "text/html; charset=utf-8", page(desk).as_bytes()).await
        }
        ("GET", path) if path.starts_with("f/") => {
            match path[2..].parse::<usize>().ok().and_then(|index| desk.offer.files.get(index)) {
                Some((name, size, place)) => give(client.get_mut(), desk, name, *size, place).await,
                None => answer(client.get_mut(), "404 Not Found", "text/plain", b"").await,
            }
        }
        ("PUT", "up") => {
            let name = query.strip_prefix("name=").map(decode).unwrap_or_default();
            let (Some(length), Some(into)) = (asked.length, &desk.offer.into) else {
                return answer(client.get_mut(), "400 Bad Request", "text/plain", b"").await;
            };
            let name = safe_name(name.rsplit(['/', '\\']).next().unwrap_or(""), true);
            (desk.tell)(json!({ "step": "receiving", "name": name }));
            match receive(&mut client, desk, into, &name, length).await {
                Ok(name) => {
                    (desk.tell)(json!({ "step": "received", "name": name }));
                    answer(client.get_mut(), "200 OK", "text/plain", b"ok").await
                }
                Err(error) => {
                    (desk.tell)(json!({ "step": "failed", "name": name, "error": error }));
                    answer(client.get_mut(), "500 Internal Server Error", "text/plain", b"").await
                }
            }
        }
        _ => answer(client.get_mut(), "404 Not Found", "text/plain", b"").await,
    }
}

async fn answer(client: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        body.len()
    );
    client.write_all(head.as_bytes()).await?;
    client.write_all(body).await?;
    client.flush().await?;
    client.shutdown().await
}

async fn give(client: &mut TcpStream, desk: &Desk, name: &str, size: u64, place: &Place) -> std::io::Result<()> {
    (desk.tell)(json!({ "step": "sending", "name": name }));
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {size}\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n",
        encode(name)
    );
    client.write_all(head.as_bytes()).await?;
    let sent = match place {
        Place::Here(path) => {
            let mut file = tokio::fs::File::open(path).await?;
            tokio::io::copy(&mut file, client).await.map(|_| ()).map_err(Error::from)
        }
        Place::There(session, path) => {
            async {
                let mut remote = session.borrow().await?;
                remote.download(path, 0, client, &Progress::default()).await?;
                session.give_back(remote);
                Ok(())
            }
            .await
        }
    };
    (desk.tell)(match sent {
        Ok(()) => json!({ "step": "sent", "name": name }),
        Err(error) => json!({ "step": "failed", "name": name, "error": error }),
    });
    client.flush().await?;
    client.shutdown().await
}

async fn receive(
    client: &mut BufReader<TcpStream>,
    desk: &Desk,
    into: &Place,
    name: &str,
    length: u64,
) -> Result<String> {
    let mut body = client.take(length);
    match into {
        Place::Here(folder) => {
            let (mut file, name) = {
                let _alone = desk.arriving.lock().await;
                let taken = |name: &str| folder.join(name).symlink_metadata().is_ok();
                let name = if taken(name) { free_name(name, taken) } else { name.to_owned() };
                (tokio::fs::File::create_new(folder.join(&name)).await?, name)
            };
            let count = tokio::io::copy(&mut body, &mut file).await;
            file.flush().await?;
            if count.as_ref().ok() != Some(&length) {
                tokio::fs::remove_file(folder.join(&name)).await.ok();
                return Err(Error::new("connection_lost", ""));
            }
            Ok(name)
        }
        Place::There(session, folder) => {
            // One at a time: the free name is only free until someone takes it.
            let _alone = desk.arriving.lock().await;
            let names: Vec<String> = session.list(folder).await?.into_iter().map(|entry| entry.name).collect();
            let taken = |name: &str| names.iter().any(|other| other == name);
            let name = if taken(name) { free_name(name, taken) } else { name.to_owned() };
            let target = join(folder, &name);
            let mut remote = session.borrow().await?;
            let progress = Progress::default();
            let sent = remote.upload(&target, 0, &mut body, &progress).await;
            let count = progress.done.load(std::sync::atomic::Ordering::Relaxed);
            if sent.is_ok() && count == length {
                session.give_back(remote);
                return Ok(name);
            }
            // Half a photo is worth nothing.
            if let Ok(mut remote) = session.borrow().await {
                remote.remove_file(&target).await.ok();
                session.give_back(remote);
            }
            Err(sent.err().unwrap_or_else(|| Error::new("connection_lost", "")))
        }
    }
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|pair| std::str::from_utf8(pair).ok());
        match hex.filter(|_| bytes[at] == b'%').and_then(|pair| u8::from_str_radix(pair, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn weight(size: u64, french: bool) -> String {
    let units = if french { ["o", "Ko", "Mo", "Go"] } else { ["B", "KB", "MB", "GB"] };
    let (mut value, mut unit) = (size as f64, 0);
    while value >= 1024.0 && unit < 3 {
        value /= 1024.0;
        unit += 1;
    }
    let text = if unit == 0 { size.to_string() } else { format!("{value:.1}") };
    format!("{}&nbsp;{}", if french { text.replace('.', ",") } else { text }, units[unit])
}

fn page(desk: &Desk) -> String {
    let word = |key: &str| escape(desk.offer.words[key].as_str().unwrap_or(key));
    let french = desk.offer.words["lang"] == "fr";
    let files: String = desk
        .offer
        .files
        .iter()
        .enumerate()
        .map(|(index, (name, size, _))| {
            format!(
                r#"<a class="file" href="f/{index}" download><span>{}</span><small>{}</small></a>"#,
                escape(name),
                weight(*size, french)
            )
        })
        .collect();
    let get = if files.is_empty() { String::new() } else { format!("<h2>{}</h2>{files}", word("get")) };
    let send = if desk.offer.into.is_some() {
        format!(
            r#"<h2>{}</h2><label class="pick"><input type="file" multiple>{}</label><ul id="list" data-done="{}" data-failed="{}"></ul>"#,
            word("send"),
            word("choose"),
            word("done"),
            word("failed")
        )
    } else {
        String::new()
    };
    include_str!("share.html")
        .replace("{lang}", &word("lang"))
        .replace("{title}", &word("title"))
        .replace("{help}", &word("help"))
        // The names of the files come last: they could hold one of the marks above.
        .replace("{send}", &send)
        .replace("{get}", &get)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn talk(host: &str, text: String) -> String {
        let mut client = TcpStream::connect(host).await.unwrap();
        client.write_all(text.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        client.read_to_end(&mut answer).await.unwrap();
        String::from_utf8_lossy(&answer).into_owned()
    }

    #[tokio::test]
    async fn a_phone_takes_and_sends_files_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        let file = ("é <b>.txt".to_owned(), 5, Place::Here(dir.path().join("a.txt")));
        let offer = Offer { files: vec![file], into: Some(Place::Here(dir.path().into())), words: json!({}) };
        let stop = CancellationToken::new();
        let open = open(offer, Ipv4Addr::LOCALHOST, stop.clone(), |_| {}).await.unwrap();
        let url = open["url"].as_str().unwrap().trim_start_matches("http://").to_owned();
        let (host, path) = url.split_once('/').unwrap();
        let get = |path: &str, host_line: &str| format!("GET {path} HTTP/1.1\r\nHost: {host_line}\r\n\r\n");

        let page = talk(host, get(&format!("/{path}"), host)).await;
        assert!(page.contains("é &lt;b&gt;.txt") && !page.contains("<b>"), "{page}");
        let file = talk(host, get(&format!("/{path}f/0"), host)).await;
        assert!(file.ends_with("\r\n\r\nhello") && file.contains("filename*=UTF-8''%C3%A9%20%3Cb%3E.txt"), "{file}");

        // Another token, another name for this computer, a file that was not offered.
        for (path, host_line) in
            [("/".to_owned(), host), (format!("/{path}"), "evil.org"), (format!("/{path}f/1"), host)]
        {
            let answer = talk(host, get(&path, host_line)).await;
            assert!(answer.starts_with("HTTP/1.1 40"), "{path} {host_line}: {answer}");
        }

        let put = |name: &str, length: usize, body: &str| {
            format!("PUT /{path}up?name={name} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {length}\r\n\r\n{body}")
        };
        assert!(talk(host, put("..%2F..%2Fphoto.jpg", 3, "abc")).await.starts_with("HTTP/1.1 200"));
        assert_eq!(std::fs::read(dir.path().join("photo.jpg")).unwrap(), b"abc");
        assert!(talk(host, put("photo.jpg", 2, "de")).await.starts_with("HTTP/1.1 200"));
        assert_eq!(std::fs::read(dir.path().join("photo (2).jpg")).unwrap(), b"de");

        stop.cancel();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(TcpStream::connect(host).await.is_err());
        assert_eq!((weight(17, true), weight(28_160, true)), ("17&nbsp;o".into(), "27,5&nbsp;Ko".into()));
        let rows = open["code"].as_array().unwrap();
        assert!(rows.len() >= 21 && rows.iter().all(|row| row.as_str().unwrap().len() == rows.len()));
    }
}
