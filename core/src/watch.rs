//! Watches folders and files of this computer, and says which ones were saved.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::error::{Error, Result};

/// Editors write a file in several steps: it is only sent once it has been quiet for a moment.
const QUIET: Duration = Duration::from_millis(600);

/// Stops watching when it is dropped.
pub struct Watch {
    _watcher: RecommendedWatcher,
    _stop: tokio::sync::oneshot::Sender<()>,
}

/// Calls `saved` with the files that changed under `root`, in batches.
pub fn start(root: &Path, saved: impl Fn(Vec<PathBuf>) + Send + 'static) -> Result<Watch> {
    let trouble = |error: notify::Error| {
        Error::new(
            "watch",
            match &error.kind {
                notify::ErrorKind::Io(source) => crate::error::system_words(source),
                _ => error.to_string(),
            },
        )
    };
    let waiting: Arc<Mutex<HashMap<PathBuf, Instant>>> = Arc::default();
    let seen = waiting.clone();
    // The watcher answers with real paths, so the comparison needs the real root.
    let root = root.canonicalize()?;
    let base = root.clone();
    let single = root.is_file();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if !matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
            return;
        }
        let mut seen = seen.lock().unwrap();
        for path in event.paths {
            let wanted = if single { path == base } else { path.strip_prefix(&base).is_ok_and(|rest| !is_noise(rest)) };
            if wanted {
                seen.insert(path, Instant::now());
            }
        }
    })
    .map_err(trouble)?;
    // Many editors replace the file by a new one: its folder has to be watched.
    let (place, mode) = if single {
        (root.parent().unwrap_or(&root).to_owned(), RecursiveMode::NonRecursive)
    } else {
        (root, RecursiveMode::Recursive)
    };
    watcher.watch(&place, mode).map_err(trouble)?;

    let (stop, mut stopped) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut stopped => return,
                () = tokio::time::sleep(Duration::from_millis(150)) => {}
            }
            let ready: Vec<PathBuf> = {
                let mut waiting = waiting.lock().unwrap();
                let quiet = waiting.iter().filter(|(_, at)| at.elapsed() > QUIET).map(|(path, _)| path.clone());
                let quiet: Vec<_> = quiet.collect();
                waiting.retain(|path, _| !quiet.contains(path));
                quiet
            };
            let files: Vec<PathBuf> = ready.into_iter().filter(|path| path.is_file()).collect();
            if !files.is_empty() {
                saved(files);
            }
        }
    });
    Ok(Watch { _watcher: watcher, _stop: stop })
}

/// Files that programs keep for themselves while they work.
fn is_noise(path: &Path) -> bool {
    let folders = [".git", ".svn", "node_modules", "__pycache__", ".idea", ".vscode"];
    let inside = path.components().any(|part| match part {
        Component::Normal(name) => folders.iter().any(|folder| name == *folder),
        _ => false,
    });
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ends = [".swp", ".swx", ".tmp", ".crdownload", ".part", ".rivpart", "~"];
    inside
        || ends.iter().any(|end| name.ends_with(end))
        || ["~$", ".#", ".ds_store", "thumbs.db"].iter().any(|start| name.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_files_are_left_out() {
        for noise in [".git/index", "a/node_modules/b.js", "x.swp", "~$report.docx", "a.txt~", ".DS_Store"] {
            assert!(is_noise(Path::new(noise)), "{noise}");
        }
        for wanted in ["index.html", ".htaccess", "css/style.css", "git/readme"] {
            assert!(!is_noise(Path::new(wanted)), "{wanted}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_saved_file_is_announced_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("css")).unwrap();
        let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
        let watch = start(dir.path(), move |files| drop(send.send(files))).unwrap();
        let file = dir.path().join("css/a.css");
        for text in ["a", "ab", "abc"] {
            std::fs::write(&file, text).unwrap();
            std::fs::write(dir.path().join("a.tmp"), text).unwrap();
        }
        let files = tokio::time::timeout(Duration::from_secs(5), receive.recv()).await.unwrap().unwrap();
        assert_eq!(files, [file.canonicalize().unwrap()]);
        drop(watch);
        assert!(receive.recv().await.is_none(), "nothing runs after the watch is dropped");
    }
}
