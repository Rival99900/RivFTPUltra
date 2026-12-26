//! Servers have no recycle bin, so the app brings one: a hidden folder in the home of the
//! account. Deleting becomes moving, which is instant and can be undone.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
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

/// Moves the items to the bin, each time in a folder of its own named after the moment. When
/// the account cannot do that, nothing is touched and the error says `no_trash`.
pub async fn put(remote: &mut Remote, home: &str, paths: &[String]) -> Result<Vec<Moved>> {
    let bin = folder(home);
    if paths.iter().any(|path| *path == bin || path.starts_with(&format!("{bin}/"))) {
        return Err(Error::new("no_trash", "already in the bin"));
    }
    let refuse = |error: Error| if error.is_connection() { error } else { Error::new("no_trash", error.message) };
    if remote.stat(&bin).await?.is_none() {
        remote.make_dir(&bin).await.map_err(refuse)?;
        // Only the account itself has a reason to look inside. Not every server can do this.
        remote.chmod(&bin, 0o700).await.ok();
        // On some web hosts the home is the site itself: what is deleted must not stay public.
        let closed = b"Require all denied\nDeny from all\n";
        remote.upload(&join(&bin, ".htaccess"), 0, &mut &closed[..], &Progress::default()).await.ok();
    }
    let stamp = crate::time::format_ftp(crate::time::now());
    let mut day = join(&bin, &stamp);
    let mut again = 2;
    while remote.stat(&day).await?.is_some() {
        day = join(&bin, &format!("{stamp}-{again}"));
        again += 1;
    }
    remote.make_dir(&day).await.map_err(refuse)?;
    let mut moved = Vec::new();
    for path in paths {
        let to = join(&day, base_name(path));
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
