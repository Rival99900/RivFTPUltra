//! "What changed?": the list of a folder is kept like a photo, and compared later with what the
//! server holds. Nothing is downloaded: names, sizes and dates are enough.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::model::{Entry, Kind, join};
use crate::remote::{Progress, Remote};
use crate::session::walk;

/// More would make a file that is slow to read again.
const MOST: usize = 200_000;
/// What the interface shows of each kind of change.
const SHOWN: usize = 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct About {
    pub id: String,
    pub path: String,
    pub at: i64,
    pub files: usize,
    pub folders: usize,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    kind: Kind,
    size: u64,
    mtime: Option<i64>,
    precise: bool,
}

type Tree = BTreeMap<String, Item>;

#[derive(Serialize, Deserialize)]
struct Photo {
    about: About,
    items: Tree,
}

/// The photos of one server, in a folder of their own.
pub struct Album(PathBuf);

impl Album {
    pub fn new(data: &Path, server: &str) -> Self {
        Self(data.join("photos").join(crate::store::short_hash(server)))
    }

    fn file(&self, id: &str) -> Result<PathBuf> {
        let fine = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
        fine.then(|| self.0.join(format!("{id}.json"))).ok_or_else(|| Error::new("bad_request", id))
    }

    /// The most recent first.
    pub fn list(&self) -> Vec<About> {
        let files = fs::read_dir(&self.0).into_iter().flatten().flatten();
        let mut out: Vec<About> = files.filter_map(|file| Some(read(&file.path()).ok()?.about)).collect();
        out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
        out
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        Ok(fs::remove_file(self.file(id)?)?)
    }

    pub async fn take(
        &self,
        remote: &mut Remote,
        root: &str,
        progress: &Progress,
        tell: impl FnMut(Value),
    ) -> Result<About> {
        let items = tree(remote, root, progress, tell).await?;
        let at = crate::time::now();
        let count = |kind| items.values().filter(|item| (item.kind == Kind::Dir) == kind).count();
        let about = About {
            id: format!("{at:x}{}", crate::store::short_hash(root)),
            path: root.to_owned(),
            at,
            files: count(false),
            folders: count(true),
            size: items.values().map(|item| item.size).sum(),
        };
        fs::create_dir_all(&self.0)?;
        fs::write(self.file(&about.id)?, serde_json::to_vec(&Photo { about: about.clone(), items })?)?;
        Ok(about)
    }

    pub async fn compare(
        &self,
        remote: &mut Remote,
        id: &str,
        progress: &Progress,
        tell: impl FnMut(Value),
    ) -> Result<Value> {
        let photo = read(&self.file(id)?)?;
        let now = tree(remote, &photo.about.path, progress, tell).await?;
        Ok(changes(&photo.about.path, &photo.items, &now))
    }
}

fn read(path: &Path) -> Result<Photo> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

async fn tree(remote: &mut Remote, root: &str, progress: &Progress, mut tell: impl FnMut(Value)) -> Result<Tree> {
    let (mut out, mut folders) = (Tree::new(), 0);
    walk(remote, root, progress, |dir, entries| {
        folders += 1;
        tell(json!({ "folders": folders, "at": dir }));
        // Our own bin moves all the time, and is not what people look for.
        if out.len() > MOST || dir.contains("/.rivftp-trash") {
            return false;
        }
        let inside = dir[root.len().min(dir.len())..].trim_start_matches('/');
        out.extend(entries.iter().filter(|entry| entry.name != ".rivftp-trash").map(|entry| {
            let Entry { kind, size, mtime, precise, .. } = *entry;
            let size = if kind == Kind::Dir { 0 } else { size };
            (join(inside, &entry.name), Item { kind, size, mtime, precise })
        }));
        true
    })
    .await?;
    if out.len() > MOST { Err(Error::new("too_many_files", MOST.to_string())) } else { Ok(out) }
}

fn changes(root: &str, before: &Tree, now: &Tree) -> Value {
    let row = |path: &str, item: &Item| json!({ "path": join(root, path), "kind": item.kind, "size": item.size, "mtime": item.mtime });
    // What is inside a new folder, or inside one that is gone, goes without saying.
    let outer = |path: &str, other: &Tree| path.rfind('/').is_none_or(|at| other.contains_key(&path[..at]));
    let (mut added, mut changed, mut gone, mut same) = (Vec::new(), Vec::new(), Vec::new(), 0);
    for (path, item) in now {
        match before.get(path) {
            None if outer(path, before) => added.push(row(path, item)),
            None => {}
            Some(old) if old.kind != item.kind || old.size != item.size || moved(old, item) => {
                let mut row = row(path, item);
                row["before"] = json!({ "size": old.size, "mtime": old.mtime });
                changed.push(row);
            }
            Some(_) => same += 1,
        }
    }
    gone.extend(
        before
            .iter()
            .filter(|(path, _)| !now.contains_key(*path) && outer(path, now))
            .map(|(path, item)| row(path, item)),
    );
    let counts = json!({ "added": added.len(), "changed": changed.len(), "gone": gone.len(), "same": same });
    for list in [&mut added, &mut changed, &mut gone] {
        list.truncate(SHOWN);
    }
    json!({ "added": added, "changed": changed, "gone": gone, "counts": counts })
}

/// The date of a folder changes with what it holds, and a date without a year or seconds is vague.
fn moved(old: &Item, now: &Item) -> bool {
    let slack = if old.precise && now.precise { 2 } else { 86_400 };
    old.kind == Kind::File && matches!((old.mtime, now.mtime), (Some(a), Some(b)) if (a - b).abs() > slack)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: Kind, size: u64, mtime: i64) -> Item {
        Item { kind, size, mtime: Some(mtime), precise: true }
    }

    #[test]
    fn only_what_really_changed_is_told() {
        let (file, dir) = (Kind::File, Kind::Dir);
        let before = Tree::from([
            ("same".into(), item(file, 1, 10)),
            ("grown".into(), item(file, 1, 10)),
            ("touched".into(), item(file, 1, 10)),
            ("folder".into(), item(dir, 0, 10)),
            ("old".into(), item(dir, 0, 10)),
            ("old/inside".into(), item(file, 1, 10)),
        ]);
        let now = Tree::from([
            ("same".into(), item(file, 1, 11)),
            ("grown".into(), item(file, 5, 10)),
            ("touched".into(), item(file, 1, 900)),
            ("folder".into(), item(dir, 0, 900)),
            ("folder/new".into(), item(file, 3, 900)),
            ("fresh".into(), item(dir, 0, 900)),
            ("fresh/inside".into(), item(file, 1, 900)),
        ]);
        let found = changes("/web", &before, &now);
        let paths = |name: &str| {
            let list = found[name].as_array().unwrap().iter();
            list.map(|item| item["path"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(paths("added"), ["/web/folder/new", "/web/fresh"]);
        assert_eq!(paths("changed"), ["/web/grown", "/web/touched"]);
        assert_eq!(paths("gone"), ["/web/old"]);
        assert_eq!(found["changed"][0]["before"]["size"], 1);
        assert_eq!(found["counts"]["same"], 2);
    }

    #[test]
    fn an_id_cannot_leave_the_album() {
        let album = Album::new(Path::new("/data"), "a.org");
        for id in ["", "../servers", "a/b", "a.b"] {
            assert!(album.file(id).is_err(), "{id}");
        }
        assert!(album.file("65a1b2").is_ok());
    }
}
