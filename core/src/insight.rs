//! What a server would say if it could talk: what is recent, what is there twice, what is risky,
//! and what a file receives while we look at it.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::model::{Entry, Kind, base_name, join};
use crate::remote::{Progress, Remote};
use crate::session::walk;

const SHOWN: usize = 500;

/// Files that systems leave everywhere and that nobody wants to send.
pub fn is_junk(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        ".ds_store" | "thumbs.db" | "ehthumbs.db" | "desktop.ini" | ".spotlight-v100" | ".trashes" | ".fseventsd"
    ) || name.starts_with("._")
}

/// The files that changed since a date, the last one first.
pub async fn recent(
    remote: &mut Remote,
    root: &str,
    since: i64,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let (mut found, mut folders, mut count): (Vec<(i64, Value)>, _, _) = (Vec::new(), 0_u64, 0_u64);
    let closed = walk(remote, root, progress, |dir, entries| {
        folders += 1;
        for entry in entries.iter().filter(|entry| entry.kind == Kind::File) {
            // A clock ahead of ours must not hide a file that was just written.
            if let Some(at) = entry.mtime.filter(|at| *at >= since) {
                count += 1;
                found.push((at, json!({ "dir": dir, "entry": entry })));
            }
        }
        if found.len() > SHOWN * 4 {
            found.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
            found.truncate(SHOWN);
        }
        tell(json!({ "folders": folders, "files": count, "at": dir }));
        !dir.contains("/.rivftp-trash")
    })
    .await?;
    found.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    found.truncate(SHOWN);
    let items: Vec<Value> = found.into_iter().map(|(_, item)| item).collect();
    Ok(json!({ "items": items, "count": count, "folders": folders, "closed": closed.len() }))
}

// ------------------------------------------------------------------ the check-up

/// Why a file deserves a look, for a website above all.
fn risk(name: &str, kind: Kind) -> Option<&'static str> {
    let name = name.to_lowercase();
    let ends = |list: &[&str]| list.iter().any(|end| name.ends_with(end));
    if kind == Kind::Dir {
        return matches!(name.as_str(), ".git" | ".svn").then_some("history");
    }
    let config = name.starts_with("wp-config.php") || name.starts_with("configuration.php");
    if (config && !name.ends_with(".php"))
        || name == ".env"
        || (name.starts_with(".env.") && !ends(&[".example", ".sample", ".dist"]))
        || matches!(name.as_str(), "id_rsa" | "id_ed25519" | "id_ecdsa" | ".htpasswd" | ".netrc" | ".pgpass")
        || ends(&[".ppk", ".kdbx", ".p12", ".pfx"])
    {
        return Some("secrets");
    }
    if ends(&[".sql", ".sql.gz", ".sql.zip", ".sqlite", ".dump"]) {
        return Some("databases");
    }
    if matches!(name.as_str(), "phpinfo.php" | "info.php" | "test.php" | "install.php" | "adminer.php" | "setup.php") {
        return Some("leftovers");
    }
    None
}

/// A check-up: how the server answers, what it protects, and the files that deserve a look.
pub async fn health(
    remote: &mut Remote,
    root: &str,
    console: bool,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let mut times = Vec::new();
    for _ in 0..3 {
        let start = Instant::now();
        remote.keep_alive().await?;
        times.push(start.elapsed().as_millis() as u64);
    }
    times.sort_unstable();
    let info = remote.info().clone();
    let space = match remote.space(root).await {
        Err(error) if error.is_connection() => return Err(error),
        space => space.ok().flatten(),
    };
    let mut found: BTreeMap<&str, (u64, Vec<Value>)> = BTreeMap::new();
    let (mut files, mut folders) = (0_u64, 0_u64);
    let closed = walk(remote, root, progress, |dir, entries| {
        folders += 1;
        let mut note = |id: &'static str, entry: &Entry| {
            let (count, items) = found.entry(id).or_default();
            *count += 1;
            if items.len() < 100 {
                items.push(json!({ "dir": dir, "entry": entry }));
            }
        };
        for entry in entries {
            files += u64::from(entry.kind == Kind::File);
            // Everything is open on a console, and it is not a website.
            if console {
                continue;
            }
            if let Some(id) = risk(&entry.name, entry.kind) {
                note(id, entry);
            }
            // The sticky bit protects shared folders such as /tmp.
            if entry.kind != Kind::Link && entry.mode.is_some_and(|mode| mode & 0o002 != 0 && mode & 0o1000 == 0) {
                note("open", entry);
            }
        }
        tell(json!({ "folders": folders, "files": files, "at": dir }));
        !dir.contains("/.rivftp-trash") && base_name(dir) != ".git"
    })
    .await?;
    let found: BTreeMap<_, _> =
        found.into_iter().map(|(id, (count, items))| (id, json!({ "count": count, "items": items }))).collect();
    Ok(json!({
        "ping": times[1], "encryption": info.encryption, "protocol": info.protocol,
        "free": space.map(|space| space.0), "total": space.and_then(|space| space.1),
        "files": files, "folders": folders, "closed": closed.len(), "found": found,
    }))
}

// ------------------------------------------------------------------ the same file twice

/// Up to this size, the content is read to be sure.
const READ: u64 = 8 << 20;

#[derive(Clone)]
struct Twin {
    path: String,
    size: u64,
    mtime: Option<i64>,
}

/// Files that exist several times. Large ones are compared by the server when it can, and are
/// otherwise only told as likely.
pub async fn twins(remote: &mut Remote, root: &str, progress: &Progress, mut tell: impl FnMut(Value)) -> Result<Value> {
    let mut sizes: BTreeMap<u64, Vec<Twin>> = BTreeMap::new();
    let (mut folders, mut files) = (0_u64, 0_u64);
    walk(remote, root, progress, |dir, entries| {
        folders += 1;
        for entry in entries.iter().filter(|entry| entry.kind == Kind::File && entry.size > 0 && !is_junk(&entry.name))
        {
            files += 1;
            let twin = Twin { path: join(dir, &entry.name), size: entry.size, mtime: entry.mtime };
            sizes.entry(entry.size).or_default().push(twin);
        }
        tell(json!({ "folders": folders, "files": files, "at": dir }));
        !dir.contains("/.rivftp-trash")
    })
    .await?;
    let alike: Vec<Vec<Twin>> = sizes.into_values().rev().filter(|group| group.len() > 1).take(2000).collect();
    let total: usize = alike.iter().map(Vec::len).sum();
    let hashes = remote.info().can_hash;
    let (mut groups, mut done, mut wasted) = (Vec::new(), 0, 0_u64);
    for group in alike {
        let sure = hashes || group[0].size <= READ;
        let mut same: HashMap<String, Vec<Twin>> = HashMap::new();
        for twin in group {
            if progress.cancel.is_cancelled() {
                return Err(Error::cancelled());
            }
            done += 1;
            tell(json!({ "folders": folders, "files": files, "compared": done, "of": total }));
            let key = if sure {
                match content(remote, &twin.path).await {
                    Ok(hash) => hash,
                    Err(error) if error.is_connection() => return Err(error),
                    Err(_) => continue,
                }
            } else {
                base_name(&twin.path).to_lowercase()
            };
            same.entry(key).or_default().push(twin);
        }
        for mut twins in same.into_values().filter(|twins| twins.len() > 1) {
            // The oldest one is probably the original.
            twins.sort_by(|a, b| a.mtime.cmp(&b.mtime).then_with(|| a.path.len().cmp(&b.path.len())));
            let size = twins[0].size;
            wasted += size * (twins.len() as u64 - 1);
            let items: Vec<Value> =
                twins.iter().map(|twin| json!({ "path": twin.path, "mtime": twin.mtime })).collect();
            groups.push(json!({ "size": size, "sure": sure, "items": items }));
        }
    }
    groups.truncate(SHOWN);
    Ok(json!({ "groups": groups, "wasted": wasted, "files": files }))
}

async fn content(remote: &mut Remote, path: &str) -> Result<String> {
    if let Some(hash) = remote.sha256(path).await? {
        return Ok(hash);
    }
    let mut bytes = Vec::new();
    remote.download(path, 0, &mut bytes, &Progress::default()).await?;
    Ok(Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect())
}

// ------------------------------------------------------------------ a file that is being written

/// What the end of a file is worth when the window opens.
const TAIL: u64 = 48 << 10;

/// Follows a file like a journal: what is added to it arrives as it is written.
pub async fn follow(
    remote: &mut Remote,
    path: &str,
    every: Duration,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let size = remote.stat(path).await?.ok_or_else(|| Error::new("not_found", path))?.size;
    let mut at = size.saturating_sub(TAIL);
    let mut left: Vec<u8> = Vec::new();
    let mut first = true;
    loop {
        let now = remote.stat(path).await?.map_or(0, |entry| entry.size);
        if now < at {
            // The file was emptied or replaced, as journals are each night.
            (at, first) = (0, false);
            left.clear();
            tell(json!({ "again": true, "hits": [0] }));
        }
        if now > at || first {
            let mut bytes = std::mem::take(&mut left);
            let from = bytes.len();
            if now > at {
                remote.download(path, at, &mut bytes, progress).await?;
            }
            at += (bytes.len() - from) as u64;
            if std::mem::take(&mut first) && size > TAIL {
                // The first line was probably cut in the middle.
                let start = bytes.iter().position(|byte| *byte == b'\n').map_or(0, |end| end + 1);
                bytes.drain(..start);
            }
            left = bytes.split_off(whole(&bytes));
            // `hits` is what makes a piece of news pass at once.
            tell(json!({ "text": String::from_utf8_lossy(&bytes), "size": at, "hits": [0] }));
        }
        tokio::select! {
            () = progress.cancel.cancelled() => return Ok(Value::Null),
            () = tokio::time::sleep(every) => {}
        }
    }
}

/// How many bytes hold whole letters: the last one can still be on its way.
fn whole(bytes: &[u8]) -> usize {
    match std::str::from_utf8(bytes) {
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        _ => bytes.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risky_names() {
        let file = |name| risk(name, Kind::File);
        for name in [".env", ".env.local", "wp-config.php.bak", "id_rsa", "site.PPK", ".htpasswd"] {
            assert_eq!(file(name), Some("secrets"), "{name}");
        }
        for name in ["wp-config.php", ".env.example", "index.php", "environment", "photo.jpg"] {
            assert_eq!(file(name), None, "{name}");
        }
        assert_eq!(file("backup.sql.gz"), Some("databases"));
        assert_eq!(file("phpinfo.php"), Some("leftovers"));
        assert_eq!(risk(".git", Kind::Dir), Some("history"));
        assert_eq!(risk("git", Kind::Dir), None);
    }

    #[test]
    fn junk_is_what_systems_leave() {
        assert!(["Thumbs.db", ".DS_Store", "._photo.jpg", "desktop.ini"].iter().all(|name| is_junk(name)));
        assert!(![".htaccess", "_config.yml", "thumbs"].iter().any(|name| is_junk(name)));
    }

    #[test]
    fn a_letter_is_not_cut() {
        let text = "déjà".as_bytes();
        assert_eq!(whole(&text[..2]), 1);
        assert_eq!(whole(text), text.len());
        assert_eq!(whole(b"\xff\xfe"), 2);
    }
}
