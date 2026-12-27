//! ZIP files in one step: a folder of the server arrives as one file, and a ZIP opens where it is.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{Error, Result};
use crate::local::{free_name, safe_name};
use crate::model::{Kind, base_name, join, parent};
use crate::remote::{Progress, Remote};
use crate::session::walk;

/// An archive that announces more is a trap.
const MOST: usize = 200_000;

fn broken(error: impl std::fmt::Display) -> Error {
    Error::new("bad_zip", error.to_string())
}

/// These are compressed already: trying again only takes time.
fn dense(name: &str) -> bool {
    let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
    "zip gz xz 7z rar bz2 zst png jpg jpeg gif webp avif mp3 ogg m4a mp4 mkv mov webm pkg apk ipa docx xlsx pptx pdf"
        .split(' ')
        .any(|known| known == end)
}

/// Brings files and folders of the server into one ZIP of this computer.
pub async fn pack(
    remote: &mut Remote,
    targets: &[(String, Kind)],
    into: &Path,
    name: &str,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    // First what there is, so that the bar means something.
    let (mut files, mut folders, mut total) = (Vec::new(), Vec::new(), 0);
    for (path, kind) in targets {
        let top = base_name(path);
        if *kind != Kind::Dir {
            let entry = remote.stat(path).await?.ok_or_else(|| Error::new("not_found", path.as_str()))?;
            total += entry.size;
            files.push((path.clone(), top.to_owned(), entry.mtime));
            continue;
        }
        walk(remote, path, progress, |dir, entries| {
            let place = join(top, dir[path.len().min(dir.len())..].trim_start_matches('/'));
            folders.push(place.trim_end_matches('/').to_owned());
            for entry in entries.iter().filter(|entry| entry.kind == Kind::File) {
                total += entry.size;
                files.push((join(dir, &entry.name), join(&place, &entry.name), entry.mtime));
            }
            true
        })
        .await?;
    }
    let taken = |name: &str| into.join(name).exists();
    let mut name = safe_name(name, cfg!(windows));
    if taken(&name) {
        name = free_name(&name, taken);
    }
    // The real name only comes at the end: half an archive looks like a whole one.
    let draft = into.join(format!("{name}.rivpart"));
    let result = async {
        let mut zip = ZipWriter::new(File::create(&draft)?);
        for folder in &folders {
            zip.add_directory(folder.as_str(), SimpleFileOptions::default()).map_err(broken)?;
        }
        let mut done = 0;
        for (path, place, mtime) in &files {
            let mut bag = tempfile::tempfile()?;
            let mut enter = tokio::fs::File::from_std(bag.try_clone()?);
            remote.download(path, 0, &mut enter, progress).await?;
            bag.seek(SeekFrom::Start(0))?;
            let method = if dense(place) { CompressionMethod::Stored } else { CompressionMethod::Deflated };
            let mut options = SimpleFileOptions::default().compression_method(method).large_file(true);
            if let Some(date) = mtime.and_then(zip_date) {
                options = options.last_modified_time(date);
            }
            // A server must not be able to make an archive that writes out of its folder.
            let place: Vec<_> = place.split('/').filter(|part| !matches!(*part, "" | "." | "..")).collect();
            zip.start_file(place.join("/"), options).map_err(broken)?;
            // Compressing a large file takes a moment: the other connections go on meanwhile.
            let (writer, count) = tokio::task::spawn_blocking(move || {
                let count = std::io::copy(&mut bag, &mut zip)?;
                Ok::<_, Error>((zip, count))
            })
            .await
            .map_err(|error| Error::new("system", error.to_string()))??;
            zip = writer;
            done += count;
            tell(json!({ "at": done, "of": total, "name": base_name(path) }));
        }
        zip.finish().map_err(broken)?;
        Ok::<_, Error>(())
    }
    .await;
    if let Err(error) = result {
        std::fs::remove_file(&draft).ok();
        return Err(error);
    }
    std::fs::rename(&draft, into.join(&name))?;
    Ok(json!({ "name": name, "files": files.len() }))
}

fn zip_date(at: i64) -> Option<zip::DateTime> {
    let text = crate::time::format_ftp(at);
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<u16>().ok();
    let small = |from, to| u8::try_from(part(from, to)?).ok();
    zip::DateTime::from_date_and_time(
        part(0, 4)?,
        small(4, 6)?,
        small(6, 8)?,
        small(8, 10)?,
        small(10, 12)?,
        small(12, 14)?,
    )
    .ok()
}

fn open(file: File) -> Result<ZipArchive<File>> {
    let zip = ZipArchive::new(file).map_err(broken)?;
    if zip.len() > MOST { Err(Error::new("too_many_files", zip.len().to_string())) } else { Ok(zip) }
}

/// A tiny archive can announce files that would fill the disk.
fn check_room(size: u128, place: &Path) -> Result<()> {
    let free = fs4::available_space(place)?;
    if size > u128::from(free) { Err(Error::new("disk_full", format!("{size} > {free}"))) } else { Ok(()) }
}

/// The next item of an archive, already out of it. None for what must not be opened: a link, or a
/// name such as `../../passwords` that tries to leave its folder.
enum Piece {
    Folder(PathBuf),
    File(PathBuf, File),
    Refused,
}

fn piece(zip: &mut ZipArchive<File>, index: usize) -> Result<Piece> {
    let mut item = zip.by_index(index).map_err(|error| match error {
        zip::result::ZipError::UnsupportedArchive(_) => Error::new("zip_locked", error.to_string()),
        error => broken(error),
    })?;
    let Some(path) = item.enclosed_name() else { return Ok(Piece::Refused) };
    if item.is_symlink() || path.as_os_str().is_empty() {
        return Ok(Piece::Refused);
    }
    if item.is_dir() {
        return Ok(Piece::Folder(path));
    }
    check_room(item.size().into(), &std::env::temp_dir())?;
    let mut bag = tempfile::tempfile()?;
    // Never more than what was announced, whatever the archive really holds.
    let size = item.size();
    std::io::copy(&mut (&mut item).take(size), &mut bag).map_err(broken)?;
    bag.flush()?;
    bag.seek(SeekFrom::Start(0))?;
    Ok(Piece::File(path, bag))
}

fn stem(name: &str) -> &str {
    let cut = name.len().saturating_sub(4);
    if name.is_char_boundary(cut) && cut > 0 && name[cut..].eq_ignore_ascii_case(".zip") { &name[..cut] } else { name }
}

/// Opens a ZIP next to itself on the server, in a new folder with its name.
pub async fn unpack(
    remote: &mut Remote,
    path: &str,
    progress: &Progress,
    mut tell: impl FnMut(Value),
) -> Result<Value> {
    let bag = tempfile::tempfile()?;
    remote.download(path, 0, &mut tokio::fs::File::from_std(bag.try_clone()?), progress).await?;
    let mut zip = tokio::task::spawn_blocking(move || open(bag))
        .await
        .map_err(|error| Error::new("system", error.to_string()))??;
    let names: Vec<String> = remote.list(parent(path)).await?.into_iter().map(|entry| entry.name).collect();
    let taken = |name: &str| names.iter().any(|other| other == name);
    let name = stem(base_name(path));
    let name = if taken(name) { free_name(name, taken) } else { name.to_owned() };
    let root = join(parent(path), &name);
    remote.make_dir(&root).await?;
    let mut made = std::collections::HashSet::from([root.clone()]);
    let (total, mut files, mut refused) = (zip.len(), 0, 0);
    for index in 0..total {
        if progress.cancel.is_cancelled() {
            return Err(Error::cancelled());
        }
        let (back, next) = tokio::task::spawn_blocking(move || {
            let next = piece(&mut zip, index);
            (zip, next)
        })
        .await
        .map_err(|error| Error::new("system", error.to_string()))?;
        zip = back;
        let (inside, file) = match next? {
            Piece::Refused => {
                refused += 1;
                continue;
            }
            Piece::Folder(path) => (path, None),
            Piece::File(path, file) => (path, Some(file)),
        };
        let parts: Vec<String> =
            inside.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
        let depth = parts.len() - usize::from(file.is_some());
        let mut dir = root.clone();
        for part in &parts[..depth] {
            dir = join(&dir, part);
            if made.insert(dir.clone()) {
                remote.make_dir(&dir).await?;
            }
        }
        if let Some(file) = file {
            let target = join(&dir, &parts[depth]);
            remote.upload(&target, 0, &mut tokio::fs::File::from_std(file), progress).await?;
            files += 1;
        }
        tell(json!({ "at": index + 1, "of": total, "name": parts.last() }));
    }
    Ok(json!({ "name": name, "files": files, "refused": refused }))
}

/// The same on this computer.
pub fn unpack_here(path: &Path) -> Result<Value> {
    let folder = path.parent().unwrap_or(path);
    let whole = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let taken = |name: &str| folder.join(name).symlink_metadata().is_ok();
    let name = stem(&whole).to_owned();
    let name = if taken(&name) { free_name(&name, taken) } else { name };
    let mut zip = open(File::open(path)?)?;
    check_room(zip.decompressed_size().unwrap_or(0), folder)?;
    let root = folder.join(&name);
    std::fs::create_dir(&root)?;
    let (mut files, mut refused) = (0, 0);
    for index in 0..zip.len() {
        let place = |inside: PathBuf| {
            let parts = inside.components().map(|part| safe_name(&part.as_os_str().to_string_lossy(), cfg!(windows)));
            parts.fold(root.clone(), |dir, part| dir.join(part))
        };
        match piece(&mut zip, index)? {
            Piece::Refused => refused += 1,
            Piece::Folder(path) => std::fs::create_dir_all(place(path))?,
            Piece::File(path, mut file) => {
                let target = place(path);
                std::fs::create_dir_all(target.parent().unwrap_or(&root))?;
                std::io::copy(&mut file, &mut File::create(target)?)?;
                files += 1;
            }
        }
    }
    Ok(json!({ "name": name, "files": files, "refused": refused }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trapped_archive_stays_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("box.ZIP");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for name in ["../../out.txt", "in/a.txt", "/root.txt"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        zip.add_symlink("link", "/etc/passwd", SimpleFileOptions::default()).unwrap();
        zip.finish().unwrap();
        let answer = unpack_here(&path).unwrap();
        assert_eq!(answer["name"], "box");
        assert_eq!(std::fs::read(dir.path().join("box/in/a.txt")).unwrap(), b"in/a.txt");
        assert!(!dir.path().join("box/link").exists() && !dir.path().join("out.txt").exists());
        assert!(answer["refused"].as_u64().unwrap() >= 2, "{answer}");
        // A second time, next to the first.
        assert_eq!(unpack_here(&path).unwrap()["name"], "box (2)");
        std::fs::write(&path, "not a zip").unwrap();
        assert_eq!(unpack_here(&path).unwrap_err().code, "bad_zip");
    }

    #[test]
    fn names_and_dates() {
        assert_eq!((stem("a.zip"), stem("A.ZIP"), stem(".zip"), stem("é"), stem("b")), ("a", "A", ".zip", "é", "b"));
        assert!(zip_date(1_798_299_422).is_some() && zip_date(0).is_none());
        assert!(dense("photo.JPG") && !dense("index.php"));
        assert_eq!(check_room(u128::MAX, Path::new(".")).unwrap_err().code, "disk_full");
    }
}
