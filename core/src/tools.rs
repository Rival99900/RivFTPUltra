//! Longer jobs on a whole folder: search, disk usage, comparison, deletion, rights check.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::{Value, json};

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

pub async fn search(
    remote: &mut Remote,
    root: &str,
    pattern: &str,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let (mut folders, mut found) = (0_usize, 0_usize);
    let closed = walk(remote, root, progress, |dir, entries| {
        folders += 1;
        let hits: Vec<Value> = entries
            .iter()
            .filter(|entry| matches(pattern, &entry.name))
            .map(|entry| json!({ "dir": dir, "entry": entry }))
            .collect();
        found += hits.len();
        tell(json!({ "folders": folders, "at": dir, "hits": hits }));
        true
    })
    .await?;
    Ok(json!({ "folders": folders, "found": found, "closed": closed.len() }))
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

/// The listing commands of an FTP server side by side, to show what each one hides.
pub async fn listing_methods(remote: &mut Remote, dir: &str) -> Result<Value> {
    let methods = match remote {
        Remote::Ftp(ftp) => within(std::time::Duration::from_secs(60), ftp.compare_methods(dir)).await?,
        Remote::Sftp(_) => vec![("SFTP".to_owned(), Some(remote.list(dir).await?.len()))],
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
