//! The deep look. Some servers never list certain files, even when asked for hidden ones, yet
//! open them for whoever knows the name. This asks for the names that matter most in practice.
//! It stays within the rights of the connected account: what the server refuses stays closed.

use std::collections::HashSet;

use crate::error::Result;
use crate::model::{Entry, Hidden, join};
use crate::remote::{Progress, Remote};

/// Names that are often hidden, from the most to the least common.
pub const COMMON: &[&str] = &[
    // Websites
    ".htaccess",
    ".htpasswd",
    ".user.ini",
    ".env",
    ".env.local",
    ".env.production",
    ".env.example",
    ".well-known",
    "robots.txt",
    "sitemap.xml",
    "index.php",
    "index.html",
    "wp-config.php",
    "wp-content",
    "wp-admin",
    "web.config",
    "php.ini",
    "error_log",
    "composer.json",
    "package.json",
    "config.php",
    "configuration.php",
    "app",
    "storage",
    // Usual folders
    "public_html",
    "www",
    "htdocs",
    "httpdocs",
    "web",
    "private",
    "logs",
    "log",
    "backup",
    "backups",
    "tmp",
    "cgi-bin",
    // Accounts and tools
    ".ssh",
    ".git",
    ".gitignore",
    ".svn",
    ".bashrc",
    ".bash_profile",
    ".profile",
    ".config",
    ".cache",
    ".trash",
    ".ftpquota",
    ".ftpaccess",
    ".npmrc",
    ".vscode",
    ".DS_Store",
    "Thumbs.db",
    "desktop.ini",
    // Consoles
    "data",
    "system_data",
    "user",
    "mnt",
    "savedata",
];

/// A longer list would look like an attack to the server, and would get the address banned.
const MOST: usize = 200;

pub async fn look(
    remote: &mut Remote,
    dir: &str,
    extra: &[String],
    progress: &Progress,
    mut step: impl FnMut(usize, usize),
) -> Result<Vec<Entry>> {
    let known: HashSet<String> = remote.list(dir).await?.into_iter().map(|entry| entry.name).collect();
    let mut seen = HashSet::new();
    let names: Vec<&str> = extra
        .iter()
        .map(|name| name.trim())
        .chain(COMMON.iter().copied())
        .filter(|name| !name.is_empty() && !name.contains('/') && *name != "." && *name != "..")
        .filter(|name| !known.contains(*name) && seen.insert(*name))
        .take(MOST)
        .collect();
    // Servers that ignore upper and lower case would answer twice for the same file.
    let lower: HashSet<String> = known.iter().map(|name| name.to_lowercase()).collect();

    let mut found = Vec::new();
    for (index, name) in names.iter().enumerate() {
        if progress.cancel.is_cancelled() {
            break;
        }
        step(index, names.len());
        if lower.contains(&name.to_lowercase()) {
            continue;
        }
        match remote.stat(&join(dir, name)).await {
            Ok(Some(mut entry)) => {
                entry.hidden = Some(Hidden::Unlisted);
                found.push(entry);
            }
            Err(error) if error.is_connection() => return Err(error),
            _ => {}
        }
    }
    Ok(found)
}
