//! Servers have no recycle bin, so the app brings one: a hidden folder in the home of the
//! account. Deleting becomes moving, which is instant and can be undone.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::local::free_name;
use crate::model::{base_name, join, parent};
use crate::remote::{Progress, Remote};

const FOLDER: &str = ".rivftp-trash";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Moved {
    pub from: String,
    pub to: String,
}

pub fn folder(home: &str) -> String {
    join(home, FOLDER)
}

/// A console has several disks and a root that cannot be written, and nothing moves from one disk
/// to another. So each disk has its own bin, and the disks of the system have none.
pub fn console_folder(path: &str) -> Option<String> {
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let disk = match parts.next()? {
        top @ ("data" | "user") => format!("/{top}"),
        "mnt" => match parts.next()? {
            disk if disk.starts_with("usb") || disk.starts_with("ext") => format!("/mnt/{disk}"),
            _ => return None,
        },
        _ => return None,
    };
    // The disk itself is not something to throw away.
    parts.next().map(|_| join(&disk, FOLDER))
}

/// Moves the items to the bin, each time in a folder of its own named after the moment. When
/// the account cannot do that, nothing is touched and the error says `no_trash`.
pub async fn put(remote: &mut Remote, bin: &str, paths: &[String]) -> Result<Vec<Moved>> {
    if paths.iter().any(|path| path == bin || path.starts_with(&format!("{bin}/"))) {
        return Err(Error::new("no_trash", "already in the bin"));
    }
    let refuse = |error: Error| if error.is_connection() { error } else { Error::new("no_trash", error.message) };
    if remote.stat(bin).await?.is_none() {
        remote.make_dir(bin).await.map_err(refuse)?;
        // Only the account itself has a reason to look inside. Not every server can do this.
        remote.chmod(bin, 0o700).await.ok();
        // On some web hosts the home is the site itself: what is deleted must not stay public.
        let closed = b"Require all denied\nDeny from all\n";
        remote.upload(&join(bin, ".htaccess"), 0, &mut &closed[..], &Progress::default()).await.ok();
    }
    let stamp = crate::time::format_ftp(crate::time::now());
    let mut day = join(bin, &stamp);
    let mut again = 2;
    while remote.stat(&day).await?.is_some() {
        day = join(bin, &format!("{stamp}-{again}"));
        again += 1;
    }
    remote.make_dir(&day).await.map_err(refuse)?;
    let mut moved = Vec::new();
    let mut names = HashSet::new();
    for path in paths {
        // Two files from two folders can have the same name: one would erase the other.
        let mut name = base_name(path).to_owned();
        if names.contains(&name) {
            name = free_name(&name, |other| names.contains(other));
        }
        let to = join(&day, &name);
        names.insert(name);
        if let Err(error) = remote.rename(path, &to).await {
            // All or nothing: what was already moved goes back.
            for item in &moved {
                let Moved { from, to } = item;
                remote.rename(to, from).await?;
            }
            remote.remove_dir(&day).await.ok();
            return Err(refuse(error));
        }
        moved.push(Moved { from: path.clone(), to });
    }
    Ok(moved)
}

/// Puts the items back where they were. A name taken since then is never crushed.
pub async fn restore(remote: &mut Remote, items: &[Moved]) -> Result<()> {
    for Moved { from, to } in items {
        if remote.stat(from).await?.is_some() {
            return Err(Error::new("exists", from));
        }
        remote.rename(to, from).await?;
    }
    if let Some(item) = items.first() {
        // Empty now, unless something else was put there.
        remote.remove_dir(parent(&item.to)).await.ok();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_disk_of_a_console_has_its_bin() {
        assert_eq!(console_folder("/data/GoldHEN/x.json").as_deref(), Some("/data/.rivftp-trash"));
        assert_eq!(console_folder("/mnt/usb0/a").as_deref(), Some("/mnt/usb0/.rivftp-trash"));
        for path in ["/data", "/", "/system/x", "/mnt/usb0", "/mnt/sandbox/a", "/system_data/priv/a"] {
            assert_eq!(console_folder(path), None, "{path}");
        }
    }
}
