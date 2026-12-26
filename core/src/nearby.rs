//! Finds the file servers of the home network, so nobody has to look for an IP address.
//! Only the private network of this computer is asked, and only on the usual ports.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use futures::stream::{self, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::error::{Error, Result};
use crate::remote::Progress;

/// FTP, SSH, implicit FTPS, then the ports of phones and consoles.
const PORTS: [u16; 6] = [21, 22, 990, 2121, 2221, 1337];
const KNOCK: Duration = Duration::from_millis(600);
const AT_ONCE: usize = 256;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub host: String,
    pub port: u16,
    /// `sftp`, `ftp` or `ftps-implicit`.
    pub protocol: &'static str,
    /// The first words of the server.
    pub banner: String,
    /// The starting point of the app that fits best.
    pub template: &'static str,
}

/// Up to 254 addresses around each private address of this computer.
fn neighbors() -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    let mine: Vec<Ipv4Addr> = interfaces
        .iter()
        .filter(|item| !item.is_loopback())
        .filter_map(|item| match item.ip() {
            IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        })
        .take(4)
        .collect();
    for ip in &mine {
        let [a, b, c, _] = ip.octets();
        out.extend((1..255).map(|d| Ipv4Addr::new(a, b, c, d)).filter(|ip| !mine.contains(ip)));
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub async fn find(progress: &Progress, tell: impl FnMut(Value)) -> Result<Vec<Device>> {
    let addresses = neighbors();
    if addresses.is_empty() {
        return Err(Error::new("no_network", ""));
    }
    scan(addresses, &PORTS, progress, tell).await
}

async fn scan(
    addresses: Vec<Ipv4Addr>,
    ports: &[u16],
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Vec<Device>> {
    let doors: Vec<SocketAddr> =
        ports.iter().flat_map(|port| addresses.iter().map(|ip| SocketAddr::from((*ip, *port)))).collect();
    let total = doors.len();
    let mut knocks = stream::iter(doors).map(knock).buffer_unordered(AT_ONCE);
    let mut found = Vec::new();
    let mut done = 0;
    while let Some(device) = knocks.next().await {
        if progress.cancel.is_cancelled() {
            return Err(Error::cancelled());
        }
        done += 1;
        found.extend(device);
        tell(json!({ "at": done, "of": total }));
    }
    found.sort_by_key(|device: &Device| (device.host.parse::<Ipv4Addr>().ok(), device.port));
    Ok(found)
}

async fn knock(door: SocketAddr) -> Option<Device> {
    let mut stream = timeout(KNOCK, TcpStream::connect(door)).await.ok()?.ok()?;
    let mut hello = [0; 256];
    let count = timeout(KNOCK * 3, stream.read(&mut hello)).await.map_or(0, |read| read.unwrap_or(0));
    let banner = String::from_utf8_lossy(&hello[..count]).lines().next().unwrap_or("").trim().to_owned();
    let (protocol, template) = recognize(door.port(), &banner)?;
    Some(Device { host: door.ip().to_string(), port: door.port(), protocol, banner, template })
}

/// An open port is not enough: the server must greet like a file server.
fn recognize(port: u16, banner: &str) -> Option<(&'static str, &'static str)> {
    if banner.starts_with("SSH-") {
        return Some(("sftp", "ssh"));
    }
    if port == 990 {
        return Some(("ftps-implicit", "nas"));
    }
    if !banner.starts_with("220") {
        return None;
    }
    Some(("ftp", if matches!(port, 2121 | 1337) { "console" } else { "nas" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn only_file_servers_are_kept() {
        assert_eq!(recognize(21, "220 FTP Server"), Some(("ftp", "nas")));
        assert_eq!(recognize(2121, "220 ready"), Some(("ftp", "console")));
        assert_eq!(recognize(22, "SSH-2.0-OpenSSH_9.6"), Some(("sftp", "ssh")));
        assert_eq!(recognize(1337, "HTTP/1.1 400"), None);
        assert_eq!(recognize(21, ""), None);
    }

    #[tokio::test]
    async fn a_server_is_found_by_its_greeting() {
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = door.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut client, _)) = door.accept().await {
                client.write_all(b"220 Hello\r\n").await.ok();
            }
        });
        let found = scan(vec![Ipv4Addr::LOCALHOST], &[port], &Progress::default(), |_| {}).await.unwrap();
        assert_eq!((found.len(), found[0].banner.as_str()), (1, "220 Hello"));
    }
}
