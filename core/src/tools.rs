//! Longer jobs on a whole folder: search, disk usage, comparison, deletion, rights check.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::ftp::within;
use crate::model::{Entry, Kind, join};
use crate::remote::{Progress, Remote};
use crate::session::walk;

/// `*.php`, `image?.png`, or a plain piece of the name. Upper and lower case are the same.
pub fn matches(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.to_lowercase(), name.to_lowercase());
    if !pattern.contains(['*', '?']) {
        return name.contains(&pattern);
    }
    let (pattern, name): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut p, mut n, mut star) = (0, 0, None);
    while n < name.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if let Some((at, from)) = star {
            p = at + 1;
            n = from + 1;
            star = Some((at, n));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// The whole name, with `*` and `?` when they are used.
pub fn is_named(pattern: &str, name: &str) -> bool {
    if pattern.contains(['*', '?']) { matches(pattern, name) } else { pattern.to_lowercase() == name.to_lowercase() }
}

/// What to look for. Everything that is asked must be true at once.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Query {
    pub pattern: String,
    /// Only the items that other programs do not show.
    pub hidden: bool,
    /// Words inside the file.
    pub inside: String,
}

/// Files larger than this are not opened to look for words.
const READABLE: u64 = 4 << 20;

pub async fn search(
    remote: &mut Remote,
    root: &str,
    query: &Query,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let (mut folders, mut found, mut closed) = (0_usize, 0_usize, 0_usize);
    let words = query.inside.to_lowercase();
    let mut todo = vec![root.to_owned()];
    while let Some(dir) = todo.pop() {
        if progress.cancel.is_cancelled() {
            return Err(Error::cancelled());
        }
        let entries = match remote.list(&dir).await {
            Ok(entries) => entries,
            Err(error) if error.is_connection() || dir == root => return Err(error),
            Err(_) => {
                closed += 1;
                continue;
            }
        };
        folders += 1;
        todo.extend(entries.iter().filter(|entry| entry.kind == Kind::Dir).map(|entry| join(&dir, &entry.name)));
        let hit = |entry: &&Entry| {
            matches(&query.pattern, &entry.name)
                && (!query.hidden || entry.hidden.is_some())
                && (words.is_empty() || (entry.kind == Kind::File && entry.size <= READABLE))
        };
        let mut hits = Vec::new();
        for entry in entries.iter().filter(hit) {
            if progress.cancel.is_cancelled() {
                return Err(Error::cancelled());
            }
            if words.is_empty() || holds(remote, &join(&dir, &entry.name), &words).await? {
                hits.push(json!({ "dir": dir, "entry": entry }));
            }
        }
        found += hits.len();
        tell(json!({ "folders": folders, "at": dir, "hits": hits }));
    }
    Ok(json!({ "folders": folders, "found": found, "closed": closed }))
}

async fn holds(remote: &mut Remote, path: &str, words: &str) -> Result<bool> {
    let mut bytes = Vec::new();
    match remote.download(path, 0, &mut bytes, &Progress::default()).await {
        Err(error) if error.is_connection() => Err(error),
        read => Ok(read.is_ok() && String::from_utf8_lossy(&bytes).to_lowercase().contains(words)),
    }
}

/// Which items of a folder receive new rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reach {
    /// The chosen items and nothing else.
    Chosen,
    All,
    Files,
    Folders,
}

pub async fn set_rights(
    remote: &mut Remote,
    targets: &[(String, Kind)],
    mode: u32,
    reach: Reach,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let mut paths = Vec::new();
    for (path, kind) in targets {
        if *kind != Kind::Dir || reach == Reach::Chosen {
            if reach != Reach::Folders {
                paths.push(path.clone());
            }
            continue;
        }
        let mut inside = Vec::new();
        walk(remote, path, progress, |dir, entries| {
            if reach != Reach::Files {
                inside.push(dir.to_owned());
            }
            if reach != Reach::Folders {
                let files = entries.iter().filter(|entry| entry.kind == Kind::File);
                inside.extend(files.map(|entry| join(dir, &entry.name)));
            }
            true
        })
        .await?;
        // From the inside to the outside: a folder may close behind us.
        inside.sort_by_key(|path| std::cmp::Reverse(path.matches('/').count()));
        paths.extend(inside);
    }
    let (mut done, mut failed) = (0_u64, Vec::new());
    for path in paths {
        if progress.cancel.is_cancelled() {
            return Err(Error::cancelled());
        }
        match remote.chmod(&path, mode & 0o7777).await {
            Ok(()) => done += 1,
            Err(error) if error.is_connection() => return Err(error),
            Err(error) => failed.push(json!({ "path": path, "error": error })),
        }
        tell(json!({ "done": done, "at": path }));
    }
    Ok(json!({ "done": done, "failed": failed }))
}

/// How much some items weigh, everything inside them included.
pub async fn measure(
    remote: &mut Remote,
    targets: &[(String, Kind)],
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let (mut size, mut files, mut folders, mut hidden, mut closed) = (0, 0_u64, 0_u64, 0_u64, 0);
    for (path, kind) in targets {
        if *kind != Kind::Dir {
            files += 1;
            size += remote.stat(path).await?.map_or(0, |entry| entry.size);
            continue;
        }
        let refused = walk(remote, path, progress, |dir, entries| {
            folders += u64::from(dir != path);
            for entry in entries {
                hidden += u64::from(entry.hidden.is_some());
                if entry.kind != Kind::Dir {
                    files += 1;
                    size += entry.size;
                }
            }
            tell(json!({ "size": size, "files": files, "folders": folders }));
            true
        })
        .await?;
        closed += refused.len();
    }
    Ok(json!({ "size": size, "files": files, "folders": folders, "hidden": hidden, "closed": closed }))
}

/// The same on this computer.
pub fn measure_here(paths: &[std::path::PathBuf]) -> Value {
    let (mut size, mut files, mut folders, mut hidden, mut closed) = (0, 0_u64, 0_u64, 0_u64, 0_u64);
    let mut todo = paths.to_vec();
    while let Some(path) = todo.pop() {
        let Ok(info) = std::fs::symlink_metadata(&path) else {
            closed += 1;
            continue;
        };
        let first = paths.contains(&path);
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        hidden += u64::from(!first && crate::local::describe(name, &path, &info).hidden.is_some());
        if !info.is_dir() {
            files += 1;
            size += info.len();
            continue;
        }
        folders += u64::from(!first);
        match std::fs::read_dir(&path) {
            Ok(inside) => todo.extend(inside.flatten().map(|item| item.path())),
            Err(_) => closed += 1,
        }
    }
    json!({ "size": size, "files": files, "folders": folders, "hidden": hidden, "closed": closed })
}

/// The SHA-256 of a file of the server. When the server cannot compute it, the file is read to
/// the end without being kept.
pub async fn fingerprint(
    remote: &mut Remote,
    path: &str,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<String> {
    if let Some(hash) = remote.sha256(path).await? {
        return Ok(hash);
    }
    let size = remote.stat(path).await?.map_or(0, |entry| entry.size);
    let (mut enter, mut exit) = tokio::io::duplex(256 << 10);
    let read = async {
        remote.download(path, 0, &mut enter, progress).await?;
        drop(enter);
        Ok(())
    };
    let sum = async {
        use tokio::io::AsyncReadExt;
        let (mut hasher, mut chunk, mut done) = (Sha256::new(), vec![0; 128 << 10], 0);
        loop {
            let count = exit.read(&mut chunk).await?;
            if count == 0 {
                return Ok::<_, Error>(hex(hasher));
            }
            hasher.update(&chunk[..count]);
            done += count as u64;
            tell(json!({ "at": done, "of": size }));
        }
    };
    tokio::try_join!(read, sum).map(|((), hash)| hash)
}

pub fn fingerprint_here(path: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut hasher)?;
    Ok(hex(hasher))
}

fn hex(hasher: Sha256) -> String {
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Where the space goes: the size of each item of the folder, and the largest files.
pub async fn usage(remote: &mut Remote, root: &str, progress: &Progress, mut tell: impl FnMut(Value)) -> Result<Value> {
    #[derive(Serialize)]
    struct Item {
        name: String,
        kind: Kind,
        size: u64,
        files: u64,
        hidden: bool,
    }
    let mut items: BTreeMap<String, Item> = BTreeMap::new();
    let mut largest: Vec<(u64, String)> = Vec::new();
    let (mut total, mut files, mut folders) = (0, 0_u64, 0_u64);
    let closed = walk(remote, root, progress, |dir, entries| {
        folders += 1;
        let inside =
            dir[root.len().min(dir.len())..].trim_start_matches('/').split('/').next().unwrap_or("").to_owned();
        for entry in entries {
            if inside.is_empty() {
                items.insert(
                    entry.name.clone(),
                    Item {
                        name: entry.name.clone(),
                        kind: entry.kind,
                        size: 0,
                        files: 0,
                        hidden: entry.hidden.is_some(),
                    },
                );
            }
            if entry.kind == Kind::File {
                files += 1;
                total += entry.size;
                let key = if inside.is_empty() { &entry.name } else { &inside };
                if let Some(item) = items.get_mut(key) {
                    item.size += entry.size;
                    item.files += 1;
                }
                largest.push((entry.size, join(dir, &entry.name)));
            }
        }
        largest.sort_by_key(|file| std::cmp::Reverse(file.0));
        largest.truncate(30);
        tell(json!({ "folders": folders, "files": files, "size": total, "at": dir }));
        true
    })
    .await?;
    let mut items: Vec<Item> = items.into_values().collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.size));
    let largest: Vec<Value> = largest.into_iter().map(|(size, path)| json!({ "size": size, "path": path })).collect();
    Ok(json!({
        "size": total, "files": files, "folders": folders, "items": items, "largest": largest, "closed": closed.len(),
    }))
}

/// Deletes everything asked, hidden files included: they are the usual reason why other
/// clients answer "directory not empty".
pub async fn delete(
    remote: &mut Remote,
    targets: &[(String, Kind)],
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let (mut done, mut failed) = (0_u64, Vec::new());
    for (path, kind) in targets {
        // A link is removed itself, never what it points to.
        if *kind != Kind::Dir {
            match remote.remove_file(path).await {
                Ok(()) => done += 1,
                Err(error) if error.is_connection() => return Err(error),
                Err(error) => failed.push(json!({ "path": path, "error": error })),
            }
            tell(json!({ "done": done, "at": path }));
            continue;
        }
        let mut folders = Vec::new();
        let mut files = Vec::new();
        let walked = walk(remote, path, progress, |dir, entries| {
            folders.push(dir.to_owned());
            files.extend(entries.iter().filter(|e| e.kind != Kind::Dir).map(|e| join(dir, &e.name)));
            true
        })
        .await;
        match walked {
            Err(error) if error.is_connection() || error.code == "cancelled" => return Err(error),
            Err(error) => {
                failed.push(json!({ "path": path, "error": error }));
                continue;
            }
            Ok(closed) => failed.extend(closed.iter().map(|(path, error)| json!({ "path": path, "error": error }))),
        }
        for file in files {
            if progress.cancel.is_cancelled() {
                return Err(Error::cancelled());
            }
            match remote.remove_file(&file).await {
                Ok(()) => done += 1,
                Err(error) if error.is_connection() => return Err(error),
                Err(error) => failed.push(json!({ "path": file, "error": error })),
            }
            tell(json!({ "done": done, "at": file }));
        }
        // The deepest folders go first.
        folders.sort_by_key(|folder| std::cmp::Reverse(folder.matches('/').count()));
        for folder in folders {
            match remote.remove_dir(&folder).await {
                Ok(()) => done += 1,
                Err(error) if error.is_connection() => return Err(error),
                Err(error) => failed.push(json!({ "path": folder, "error": error })),
            }
            tell(json!({ "done": done, "at": folder }));
        }
    }
    Ok(json!({ "done": done, "failed": failed }))
}

/// What the account may do in a folder, tested for real with one tiny file that is removed.
pub async fn check_rights(remote: &mut Remote, dir: &str) -> Result<Value> {
    let mut steps = Vec::new();
    let mut note = |step: &str, result: std::result::Result<(), Error>| -> Result<bool> {
        match result {
            Err(error) if error.is_connection() => Err(error),
            result => {
                let ok = result.is_ok();
                steps.push(json!({ "step": step, "ok": ok, "error": result.err() }));
                Ok(ok)
            }
        }
    };
    let listed = remote.list(dir).await;
    let smallest = listed
        .as_ref()
        .ok()
        .and_then(|entries| {
            entries.iter().filter(|e| e.kind == Kind::File && e.size < 1 << 20).min_by_key(|entry| entry.size)
        })
        .map(|entry| join(dir, &entry.name));
    note("list", listed.map(|_| ()))?;
    if let Some(path) = smallest {
        let read = remote.download(&path, 0, &mut tokio::io::sink(), &Progress::default()).await;
        note("read", read)?;
    }

    let mark = format!(".rivftp-test-{}", crate::time::now());
    let (first, second) = (join(dir, &mark), join(dir, &format!("{mark}-2")));
    let created = remote.upload(&first, 0, &mut &b"test"[..], &Progress::default()).await;
    if note("create", created)? {
        let renamed = remote.rename(&first, &second).await;
        let now = if note("rename", renamed)? { &second } else { &first };
        let removed = remote.remove_file(now).await;
        note("delete", removed)?;
    }
    let folder = join(dir, &format!("{mark}-folder"));
    let made = remote.make_dir(&folder).await;
    if note("folder", made)? {
        remote.remove_dir(&folder).await.ok();
    }
    Ok(json!(steps))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub path: String,
    /// `local`, `remote`, `different`, or `date` when only the date changed.
    pub status: &'static str,
    /// Which side is more recent, when the dates can be compared.
    pub newer: Option<&'static str>,
    pub local: Option<Entry>,
    pub remote: Option<Entry>,
}

pub fn differences(local: &BTreeMap<String, Entry>, remote: &BTreeMap<String, Entry>) -> (Vec<Difference>, usize) {
    let (mut out, mut same) = (Vec::new(), 0);
    let paths: std::collections::BTreeSet<_> = local.keys().chain(remote.keys()).collect();
    for path in paths {
        let (here, there) = (local.get(path), remote.get(path));
        let mut newer = None;
        let status = match (here, there) {
            (Some(_), None) => "local",
            (None, Some(_)) => "remote",
            (Some(a), Some(b)) => {
                // A date read from LIST has no seconds and an unknown time zone.
                let slack = if a.precise && b.precise { 2 } else { 86_400 };
                if let (Some(a), Some(b)) = (a.mtime, b.mtime)
                    && (a - b).abs() > slack
                {
                    newer = Some(if a > b { "local" } else { "remote" });
                }
                match (a.size == b.size, newer) {
                    (false, _) => "different",
                    (true, Some(_)) => "date",
                    (true, None) => {
                        same += 1;
                        continue;
                    }
                }
            }
            (None, None) => continue,
        };
        out.push(Difference { path: path.clone(), status, newer, local: here.cloned(), remote: there.cloned() });
    }
    (out, same)
}

pub fn local_tree(root: &Path) -> Result<BTreeMap<String, Entry>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![(root.to_owned(), String::new())];
    while let Some((dir, prefix)) = todo.pop() {
        for item in std::fs::read_dir(&dir)?.flatten() {
            let Ok(info) = item.metadata() else { continue };
            let name = item.file_name().to_string_lossy().into_owned();
            let path = join(&prefix, &name);
            if info.is_dir() {
                todo.push((item.path(), path));
            } else if info.is_file() {
                out.insert(path, crate::local::describe(name, &item.path(), &info));
            }
        }
    }
    Ok(out)
}

pub async fn remote_tree(
    remote: &mut Remote,
    root: &str,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<BTreeMap<String, Entry>> {
    let mut out = BTreeMap::new();
    let mut folders = 0;
    walk(remote, root, progress, |dir, entries| {
        folders += 1;
        tell(json!({ "folders": folders, "at": dir }));
        let prefix = dir[root.len().min(dir.len())..].trim_start_matches('/');
        for entry in entries.iter().filter(|entry| entry.kind == Kind::File) {
            out.insert(join(prefix, &entry.name), entry.clone());
        }
        true
    })
    .await?;
    Ok(out)
}

/// How fast this server takes and gives. A file without meaning goes there, comes back, and is
/// deleted. Each way lasts a few seconds at most, whatever the line is.
pub async fn speed(remote: &mut Remote, dir: &str, progress: &Progress, mut tell: impl FnMut(Value)) -> Result<Value> {
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};
    const EACH: Duration = Duration::from_secs(5);
    const MOST: usize = 24 << 20;

    let mut seed = [0; 8];
    getrandom::fill(&mut seed).map_err(|error| Error::new("system", error.to_string()))?;
    let name = join(dir, &format!(".rivftp-speed-{:016x}", u64::from_le_bytes(seed)));
    // Nothing on the way can make this file smaller, and the result better than it is.
    let mut state = u64::from_le_bytes(seed) | 1;
    let mut noise = vec![0_u8; 1 << 20];
    for word in noise.chunks_mut(8) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        word.copy_from_slice(&state.to_le_bytes()[..word.len()]);
    }
    let ask = Instant::now();
    remote.stat(dir).await?;
    let ping = ask.elapsed().as_millis() as u64;

    // Doubles the size until it takes long enough to mean something.
    let mut size = 512 << 10;
    let mut sent = 0.0;
    let result: Result<(f64, f64)> = async {
        loop {
            tell(json!({ "step": "up", "at": size }));
            let data: Vec<u8> = noise.iter().copied().cycle().take(size).collect();
            let start = Instant::now();
            let part = Progress { cancel: progress.cancel.clone(), size: Some(size as u64), ..Default::default() };
            remote.upload(&name, 0, &mut &data[..], &part).await?;
            let took = start.elapsed();
            sent = size as f64 / took.as_secs_f64().max(0.001);
            if took * 3 > EACH || size * 4 > MOST {
                break;
            }
            size *= 4;
        }
        tell(json!({ "step": "down", "at": size }));
        let part = Progress { cancel: progress.cancel.clone(), ..Default::default() };
        let start = Instant::now();
        remote.download(&name, 0, &mut tokio::io::sink(), &part).await?;
        let got = part.done.load(Relaxed) as f64 / start.elapsed().as_secs_f64().max(0.001);
        Ok((sent, got))
    }
    .await;
    // Even after an error or a stop, nothing stays there.
    let cleaned = remote.remove_file(&name).await;
    let (up, down) = result?;
    cleaned?;
    Ok(json!({ "up": up as u64, "down": down as u64, "ping": ping }))
}

/// The listing commands of an FTP server side by side, to show what each one hides.
pub async fn listing_methods(remote: &mut Remote, dir: &str) -> Result<Value> {
    let methods = match remote {
        Remote::Ftp(ftp) => within(std::time::Duration::from_secs(60), ftp.compare_methods(dir)).await?,
        Remote::Sftp(_) | Remote::Scp(_) => {
            vec![(remote.info().protocol.clone(), Some(remote.list(dir).await?.len()))]
        }
    };
    let best = methods.iter().filter_map(|(_, count)| *count).max().unwrap_or(0);
    let rows: Vec<Value> = methods
        .into_iter()
        .map(|(name, count)| json!({ "name": name, "count": count, "missing": count.map(|count| best - count) }))
        .collect();
    Ok(json!(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert!(matches("*.PHP", "index.php"));
        assert!(matches("conf", ".my-Config"));
        assert!(matches("a*b?c", "aXXbbYc"));
        assert!(!matches("*.php", "index.php.bak"));
        assert!(!matches("a?", "a"));
        assert!(matches("*", ""));
    }

    fn file(size: u64, mtime: i64, precise: bool) -> Entry {
        Entry { size, mtime: Some(mtime), precise, ..Entry::new("x", Kind::File) }
    }

    #[test]
    fn only_real_differences_are_reported() {
        let local = BTreeMap::from([
            ("same".into(), file(1, 1000, true)),
            ("bigger".into(), file(2, 5000, true)),
            ("zone".into(), file(3, 10_000, true)),
            ("touched".into(), file(4, 1000, true)),
            ("new".into(), file(5, 1000, true)),
        ]);
        let remote = BTreeMap::from([
            ("same".into(), file(1, 1001, true)),
            ("bigger".into(), file(9, 1000, true)),
            ("zone".into(), file(3, 10_000 + 7200, false)),
            ("touched".into(), file(4, 9000, true)),
            ("old".into(), file(5, 1000, true)),
        ]);
        let (found, same) = differences(&local, &remote);
        let short: Vec<_> = found.iter().map(|d| (d.path.as_str(), d.status, d.newer)).collect();
        assert_eq!(same, 2);
        assert_eq!(
            short,
            [
                ("bigger", "different", Some("local")),
                ("new", "local", None),
                ("old", "remote", None),
                ("touched", "date", Some("remote")),
            ]
        );
    }
}
