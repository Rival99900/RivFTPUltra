use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    File,
    Dir,
    Link,
}

/// Why a normal FTP client would not show this item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hidden {
    /// The name starts with a dot.
    Dot,
    /// The server leaves it out unless it is asked for hidden files.
    Server,
    /// Windows hidden or system attribute.
    System,
    /// No listing command shows it: found by asking for its name.
    Unlisted,
    /// The server gives its name and nothing else, not even its size.
    Closed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// Seconds since 1970.
    pub mtime: Option<i64>,
    /// The date has seconds and a known time zone, so it can be compared.
    #[serde(default)]
    pub precise: bool,
    pub mode: Option<u32>,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub target: Option<String>,
    pub hidden: Option<Hidden>,
}

impl Entry {
    pub fn new(name: impl Into<String>, kind: Kind) -> Self {
        let name = name.into();
        let hidden = name.starts_with('.').then_some(Hidden::Dot);
        Self {
            name,
            kind,
            size: 0,
            mtime: None,
            precise: false,
            mode: None,
            owner: None,
            group: None,
            target: None,
            hidden,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    /// Encrypted FTP when the server has it, and a question when it does not.
    #[default]
    Auto,
    Ftp,
    Ftps,
    FtpsImplicit,
    Sftp,
    /// SSH without SFTP.
    Scp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Which starting point it came from: website, ssh, console, nas or other.
    pub template: String,
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Path of an SSH private key, `@agent` for the SSH agent, empty to use a password.
    pub key_file: String,
    /// Another saved SSH server to go through, by its id.
    pub jump: String,
    pub remote_dir: String,
    pub local_dir: String,
    /// How many files travel at the same time.
    pub parallel: usize,
    /// The server connects to this computer for each file. Rarely needed.
    pub active: bool,
    pub save_password: bool,
    /// Look and download, without ever changing anything there.
    pub read_only: bool,
    pub color: String,
    /// For a website: its address, to open its files in the browser.
    pub web_address: String,
    /// Favorite folders on the server.
    pub bookmarks: Vec<String>,
    #[serde(deserialize_with = "whole")]
    pub last_used: i64,
}

/// Seconds, whatever the interface kept behind the point.
fn whole<'de, D: serde::Deserializer<'de>>(from: D) -> Result<i64, D::Error> {
    f64::deserialize(from).map(|seconds| seconds as i64)
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            template: "other".into(),
            protocol: Protocol::Auto,
            host: String::new(),
            port: 0,
            user: String::new(),
            key_file: String::new(),
            jump: String::new(),
            remote_dir: String::new(),
            local_dir: String::new(),
            parallel: 3,
            active: false,
            save_password: true,
            read_only: false,
            color: String::new(),
            web_address: String::new(),
            bookmarks: Vec::new(),
            last_used: 0,
        }
    }
}

impl Profile {
    pub fn port(&self) -> u16 {
        match (self.port, self.protocol) {
            (0, Protocol::Sftp | Protocol::Scp) => 22,
            (0, Protocol::FtpsImplicit) => 990,
            (0, _) => 21,
            (port, _) => port,
        }
    }

    /// The same account of the same server.
    pub fn same_place(&self, other: &Self) -> bool {
        self.host == other.host && self.user == other.user && self.port() == other.port()
    }

    /// A PS4 or a PS5 of the home network, by its usual ports or by the name it was given.
    pub fn looks_like_console(&self) -> bool {
        let home = self.host.parse().is_ok_and(|ip: std::net::Ipv4Addr| ip.is_private());
        let name = self.name.to_lowercase();
        let named = ["ps4", "ps5", "playstation", "console"].iter().any(|word| name.contains(word));
        if self.template == "console" {
            return true;
        }
        home && !matches!(self.protocol, Protocol::Sftp | Protocol::Scp) && (named || matches!(self.port, 1337 | 2121))
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port())
    }
}

/// What the server told about itself, shown in the connection details.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub protocol: String,
    pub software: String,
    pub system: String,
    /// For instance `TLS 1.2`, empty when nothing is encrypted.
    pub encryption: String,
    pub features: Vec<String>,
    pub can_resume: bool,
    pub can_chmod: bool,
    pub can_set_time: bool,
    /// The server can copy a file by itself.
    pub can_copy: bool,
    /// The server can compute a SHA-256, to check a transfer without reading the file again.
    pub can_hash: bool,
}

/// Joins a folder and a name without doubling the slash.
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

pub fn parent(path: &str) -> &str {
    match path.trim_end_matches('/').rfind('/') {
        Some(0) | None => "/",
        Some(at) => &path[..at],
    }
}

pub fn base_name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_with_milliseconds_is_understood() {
        let profile: Profile = serde_json::from_str(r#"{ "host": "a.org", "lastUsed": 1798299422.865 }"#).unwrap();
        assert_eq!(profile.last_used, 1_798_299_422);
        assert_eq!(serde_json::to_value(&profile).unwrap()["lastUsed"], 1_798_299_422);
    }
}
