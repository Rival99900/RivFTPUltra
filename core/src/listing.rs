//! Reads what servers answer to MLSD, LIST and STAT. There is no standard for LIST, so the
//! parser accepts the Unix and the Windows styles, with missing columns.

use crate::model::{Entry, Hidden, Kind};
use crate::names::NameBook;
use crate::time;

/// Splits an answer into entries. `.` and `..` are left out.
pub fn parse_list(raw: &[u8], names: &NameBook, now: i64) -> Vec<Entry> {
    lines(raw).filter_map(|line| parse_line(line, names, now)).collect()
}

pub fn parse_mlsd(raw: &[u8], names: &NameBook) -> Vec<Entry> {
    lines(raw).filter_map(|line| parse_facts(line, names)).collect()
}

fn lines(raw: &[u8]) -> impl Iterator<Item = &[u8]> {
    raw.split(|&b| b == b'\n').map(|line| line.strip_suffix(b"\r").unwrap_or(line)).filter(|line| !line.is_empty())
}

/// One MLSD or MLST line: `type=file;size=13;modify=20261226012854; name`.
pub fn parse_facts(line: &[u8], names: &NameBook) -> Option<Entry> {
    let line = line.strip_prefix(b" ").unwrap_or(line);
    let space = line.iter().position(|&b| b == b' ')?;
    let facts = String::from_utf8_lossy(&line[..space]).into_owned();
    if !facts.contains('=') {
        return None;
    }
    let mut entry = Entry::new(names.decode(&line[space + 1..]), Kind::File);
    if entry.name.is_empty() || entry.name == "." || entry.name == ".." {
        return None;
    }
    for fact in facts.split(';') {
        let Some((key, value)) = fact.split_once('=') else { continue };
        match key.to_ascii_lowercase().as_str() {
            "type" => {
                let kind = value.to_ascii_lowercase();
                match kind.as_str() {
                    "cdir" | "pdir" => return None,
                    "dir" => entry.kind = Kind::Dir,
                    _ if kind.contains("link") => {
                        entry.kind = Kind::Link;
                        entry.target = value.split_once(':').map(|(_, target)| target.to_owned());
                    }
                    _ => {}
                }
            }
            "size" => entry.size = value.parse().unwrap_or(0),
            "modify" => {
                entry.mtime = time::parse_ftp(value);
                entry.precise = entry.mtime.is_some();
            }
            "unix.mode" => entry.mode = u32::from_str_radix(value, 8).ok().map(|mode| mode & 0o7777),
            "unix.ownername" => entry.owner = Some(value.to_owned()),
            "unix.owner" | "unix.uid" => entry.owner = entry.owner.or_else(|| Some(value.to_owned())),
            "unix.groupname" => entry.group = Some(value.to_owned()),
            "unix.group" | "unix.gid" => entry.group = entry.group.or_else(|| Some(value.to_owned())),
            "win32.ea" => {
                let bits = u32::from_str_radix(value.trim_start_matches("0x"), 16).unwrap_or(0);
                if bits & 0x6 != 0 {
                    entry.hidden = Some(Hidden::System);
                }
            }
            _ => {}
        }
    }
    Some(entry)
}

/// One LIST or STAT line, in the Unix or the Windows style.
pub fn parse_line(line: &[u8], names: &NameBook, now: i64) -> Option<Entry> {
    let start = line.iter().position(|&b| b != b' ' && b != b'\t')?;
    let line = &line[start..];
    let entry = if line[0].is_ascii_digit() { parse_windows(line, names) } else { parse_unix(line, names, now) }?;
    (!entry.name.is_empty() && entry.name != "." && entry.name != "..").then_some(entry)
}

/// The words of a line with their positions, so the name keeps its own spaces.
fn words(line: &[u8]) -> Vec<(usize, &[u8])> {
    let mut out = Vec::new();
    let mut from = None;
    for (index, &byte) in line.iter().enumerate() {
        match (byte == b' ' || byte == b'\t', from) {
            (false, None) => from = Some(index),
            (true, Some(start)) => {
                out.push((start, &line[start..index]));
                from = None;
            }
            _ => {}
        }
    }
    if let Some(start) = from {
        out.push((start, &line[start..]));
    }
    out
}

fn text(word: &[u8]) -> &str {
    std::str::from_utf8(word).unwrap_or("")
}

fn parse_unix(line: &[u8], names: &NameBook, now: i64) -> Option<Entry> {
    let words = words(line);
    let rights = text(words.first()?.1);
    let kind = match rights.as_bytes().first()? {
        b'd' => Kind::Dir,
        b'l' => Kind::Link,
        b'-' | b'b' | b'c' | b'p' | b's' => Kind::File,
        _ => return None,
    };
    if rights.len() < 10 {
        return None;
    }

    // The date is the only solid landmark: it comes right after the size.
    let (date_at, mtime) = (1..words.len().saturating_sub(2)).find_map(|at| {
        let size_before = text(words[at - 1].1).bytes().all(|b| b.is_ascii_digit());
        (at == 1 || size_before).then_some(())?;
        read_date(&words, at, now).map(|(length, time)| (at + length, (at, time)))
    })?;
    let (first, time) = mtime;
    let last = words.get(date_at - 1)?;
    // Exactly one space separates the date and the name, the others belong to the name.
    let name_at = last.0 + last.1.len() + 1;
    let mut raw_name = line.get(name_at..)?;

    let mut target = None;
    if kind == Kind::Link
        && let Some(arrow) = raw_name.windows(4).position(|part| part == b" -> ")
    {
        target = Some(names.decode(&raw_name[arrow + 4..]));
        raw_name = &raw_name[..arrow];
    }

    let mut entry = Entry::new(names.decode(raw_name), kind);
    entry.size = if first > 1 { text(words[first - 1].1).parse().unwrap_or(0) } else { 0 };
    entry.mtime = time;
    entry.mode = Some(rights_to_mode(rights));
    entry.target = target;
    // Columns between the rights and the size: links, owner, group. Some are often missing.
    let mut middle: Vec<&str> = words[1..first.max(2) - 1].iter().map(|word| text(word.1)).collect();
    if middle.len() > 1 && middle[0].bytes().all(|b| b.is_ascii_digit()) {
        middle.remove(0);
    }
    entry.owner = middle.first().map(|word| (*word).to_owned());
    entry.group = middle.get(1).map(|word| (*word).to_owned());
    Some(entry)
}

/// Reads `Dec 26 01:28`, `Dec 26 2025`, `26 Dec 2025` or `2025-12-26 01:28`.
/// Returns how many words it took.
fn read_date(words: &[(usize, &[u8])], at: usize, now: i64) -> Option<(usize, Option<i64>)> {
    let first = text(words[at].1);
    let second = text(words.get(at + 1)?.1);
    if first.len() == 10 && first.as_bytes()[4] == b'-' {
        let mut parts = first.split('-').map(|part| part.parse::<i64>().ok());
        let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
        let (hour, minute) = read_clock(second)?;
        // `ls --time-style=full-iso` adds a time zone.
        let zone = words.get(at + 2).is_some_and(|word| word.1.len() == 5 && matches!(word.1[0], b'+' | b'-'));
        return Some((2 + usize::from(zone), time::timestamp(year, month, day, hour, minute, 0)));
    }
    let (month, day) = match (month_number(first), month_number(second)) {
        (Some(month), _) => (month, second.trim_end_matches('.').parse::<i64>().ok()?),
        (None, Some(month)) => (month, first.trim_end_matches('.').parse::<i64>().ok()?),
        _ => return None,
    };
    let last = text(words.get(at + 2)?.1);
    if let Some((hour, minute)) = read_clock(last) {
        // No year: it is the last time this day happened, give or take the time zone.
        let (this_year, ..) = time::civil_from_days(now.div_euclid(86_400));
        let mut time = time::timestamp(this_year, month, day, hour, minute, 0);
        if time.is_some_and(|time| time > now + 86_400) {
            time = time::timestamp(this_year - 1, month, day, hour, minute, 0);
        }
        return Some((3, time));
    }
    let year = last.parse::<i64>().ok().filter(|year| (1970..3000).contains(year))?;
    Some((3, time::timestamp(year, month, day, 0, 0, 0)))
}

fn read_clock(word: &str) -> Option<(i64, i64)> {
    let mut parts = word.split(':');
    let clock = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    Some(clock)
}

/// English months, plus the French and German names some servers send.
fn month_number(word: &str) -> Option<i64> {
    let word = word.to_lowercase();
    let word = word.trim_end_matches('.');
    const MONTHS: [&[&str]; 12] = [
        &["jan", "janv"],
        &["feb", "févr", "fév", "fevr"],
        &["mar", "mars", "mär", "mrz"],
        &["apr", "avr", "avril"],
        &["may", "mai"],
        &["jun", "juin", "juni"],
        &["jul", "juil", "juli"],
        &["aug", "août", "aout"],
        &["sep", "sept"],
        &["oct", "okt"],
        &["nov"],
        &["dec", "déc", "dez"],
    ];
    MONTHS.iter().position(|names| names.contains(&word)).map(|index| index as i64 + 1)
}

fn rights_to_mode(rights: &str) -> u32 {
    let mut mode = 0;
    for (index, byte) in rights.bytes().skip(1).take(9).enumerate() {
        let bit = 0o400 >> index;
        let special = match index {
            2 => 0o4000,
            5 => 0o2000,
            _ => 0o1000,
        };
        match byte {
            b'-' => {}
            b'S' | b'T' => mode |= special,
            b's' | b't' => mode |= special | bit,
            _ => mode |= bit,
        }
    }
    mode
}

/// `12-26-26  01:28AM       <DIR>          wwwroot` or `... 1234 index.html`.
fn parse_windows(line: &[u8], names: &NameBook) -> Option<Entry> {
    let words = words(line);
    if words.len() < 4 {
        return None;
    }
    let date: Vec<i64> = text(words[0].1).split(['-', '/']).filter_map(|part| part.parse().ok()).collect();
    let [a, b, c] = date[..] else { return None };
    let (year, month, day) = if a > 31 { (a, b, c) } else { (c, a, b) };
    let year = match year {
        0..70 => year + 2000,
        70..100 => year + 1900,
        _ => year,
    };
    let clock = text(words[1].1).to_ascii_uppercase();
    let (mut hour, minute) = read_clock(clock.trim_end_matches(['A', 'P', 'M']))?;
    if clock.ends_with("PM") && hour < 12 {
        hour += 12;
    } else if clock.ends_with("AM") && hour == 12 {
        hour = 0;
    }
    let column = text(words[2].1);
    let kind = match column {
        "<DIR>" => Kind::Dir,
        "<JUNCTION>" | "<SYMLINK>" | "<SYMLINKD>" => Kind::Link,
        _ => Kind::File,
    };
    let size = if kind == Kind::File { column.replace([',', '.'], "").parse().ok()? } else { 0 };
    // Folders are padded with spaces, files have a single one.
    let after = words[2].0 + words[2].1.len();
    let name_at = if kind == Kind::File { after + 1 } else { words[3].0 };
    let mut entry = Entry::new(names.decode(line.get(name_at..)?), kind);
    entry.size = size;
    entry.mtime = time::timestamp(year, month, day, hour, minute, 0);
    Some(entry)
}

/// Joins two listings of the same folder. `normal` is what every client gets, `full` is what
/// the server says when it is asked for hidden files.
pub fn merge(normal: Vec<Entry>, full: Vec<Entry>) -> Vec<Entry> {
    let mut by_name: std::collections::HashMap<String, Entry> =
        full.into_iter().map(|entry| (entry.name.clone(), entry)).collect();
    let mut out = Vec::with_capacity(normal.len().max(by_name.len()));
    for mut entry in normal {
        if let Some(other) = by_name.remove(&entry.name) {
            entry.mode = entry.mode.or(other.mode);
            entry.owner = other.owner.or(entry.owner);
            entry.group = other.group.or(entry.group);
            entry.mtime = entry.mtime.or(other.mtime);
            if other.kind == Kind::Link {
                entry.kind = Kind::Link;
                entry.target = other.target.or(entry.target);
            }
        }
        out.push(entry);
    }
    let mut extra: Vec<Entry> = by_name.into_values().collect();
    for entry in &mut extra {
        entry.hidden = entry.hidden.or(Some(Hidden::Server));
    }
    extra.sort_by(|a, b| a.name.cmp(&b.name));
    out.extend(extra);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_250_000; // 26 December 2026

    fn one(line: &str) -> Entry {
        parse_line(line.as_bytes(), &NameBook::default(), NOW).unwrap_or_else(|| panic!("not understood: {line}"))
    }

    #[test]
    fn unix_lines() {
        let entry = one("-rw-r--r--    1 1000     1000     18 Dec 26 01:28 .bashrc");
        assert_eq!((entry.name.as_str(), entry.size, entry.mode), (".bashrc", 18, Some(0o644)));
        assert_eq!(entry.hidden, Some(Hidden::Dot));
        assert_eq!(entry.owner.as_deref(), Some("1000"));
        assert_eq!(entry.mtime, time::timestamp(2026, 12, 26, 1, 28, 0));

        let entry = one("drwxrwsr-t 2 root www-data 4096 Mar  1  2019 my  folder ");
        assert_eq!((entry.name.as_str(), entry.kind, entry.mode), ("my  folder ", Kind::Dir, Some(0o3775)));
        assert_eq!(entry.group.as_deref(), Some("www-data"));

        let entry = one("lrwxrwxrwx 1 a b 11 Dec 25 10:00 www -> public_html");
        assert_eq!((entry.name.as_str(), entry.target.as_deref()), ("www", Some("public_html")));
    }

    #[test]
    fn a_day_later_in_the_year_belongs_to_last_year() {
        let now = time::timestamp(2026, 1, 5, 0, 0, 0).unwrap();
        let entry = parse_line(b"-rw-r--r-- 1 a b 5 Dec 30 10:00 x", &NameBook::default(), now).unwrap();
        assert_eq!(entry.mtime, time::timestamp(2025, 12, 30, 10, 0, 0));
    }

    #[test]
    fn missing_columns_and_other_dates() {
        assert_eq!(one("-rw-rw-rw- 1 owner 512 Jan 01 2020 a.bin").size, 512);
        assert_eq!(one("-rwxrwxrwx 1 ps4 ps4 77 Dec 26  2026 eboot.bin").name, "eboot.bin");
        assert_eq!(one("-rw-r--r-- 1 a b 9 2025-03-04 11:12 log.txt").mtime, time::timestamp(2025, 3, 4, 11, 12, 0));
        assert_eq!(one("-rw-r--r-- 1 a b 9 14 févr. 2025 rose.txt").mtime, time::timestamp(2025, 2, 14, 0, 0, 0));
        assert_eq!(one("-rw-r--r--+ 1 a domain users 9 Feb 14 2025 acl.txt").size, 9);
    }

    #[test]
    fn a_file_named_like_a_date() {
        assert_eq!(one("-rw-r--r-- 1 a b 9 Feb 14 2025 Mar 3 2024 notes.txt").name, "Mar 3 2024 notes.txt");
    }

    #[test]
    fn windows_lines() {
        let entry = one("12-26-26  01:28PM       <DIR>          My site");
        assert_eq!((entry.name.as_str(), entry.kind), ("My site", Kind::Dir));
        assert_eq!(entry.mtime, time::timestamp(2026, 12, 26, 13, 28, 0));
        let entry = one("03-04-2025  12:05AM              1,234 web.config");
        assert_eq!((entry.name.as_str(), entry.size), ("web.config", 1234));
        assert_eq!(entry.mtime, time::timestamp(2025, 3, 4, 0, 5, 0));
    }

    #[test]
    fn noise_is_ignored() {
        let raw = b"total 48\r\ndrwxr-xr-x 2 a b 4096 Dec 26 01:28 .\r\ndrwxr-xr-x 2 a b 4096 Dec 26 01:28 ..\r\n\r\n213 End\r\n";
        assert!(parse_list(raw, &NameBook::default(), NOW).is_empty());
    }

    #[test]
    fn mlsd_facts() {
        let raw = b"type=cdir;modify=20261226012854; /\r\nmodify=20261226012905;perm=adfrw;size=18;type=file;UNIX.group=30;UNIX.groupname=staff;UNIX.mode=0644;UNIX.ownername=riv; a b.txt\r\ntype=OS.unix=slink:/srv; link\r\ntype=file;size=1;win32.ea=0x00000022; desktop.ini\r\n";
        let entries = parse_mlsd(raw, &NameBook::default());
        assert_eq!(entries.len(), 3);
        assert_eq!((entries[0].name.as_str(), entries[0].size, entries[0].precise), ("a b.txt", 18, true));
        assert_eq!(entries[0].group.as_deref(), Some("staff"));
        assert_eq!((entries[1].kind, entries[1].target.as_deref()), (Kind::Link, Some("/srv")));
        assert_eq!(entries[2].hidden, Some(Hidden::System));
    }

    #[test]
    fn merging_marks_what_the_server_left_out() {
        let normal = vec![Entry::new("index.html", Kind::File)];
        let full = vec![
            one("-rw-r--r-- 1 riv riv 9 Feb 14 2025 index.html"),
            one("-rw-r--r-- 1 riv riv 9 Feb 14 2025 draft"),
            one("-rw-r--r-- 1 riv riv 9 Feb 14 2025 .env"),
        ];
        let merged = merge(normal, full);
        let hidden: Vec<_> = merged.iter().map(|entry| (entry.name.as_str(), entry.hidden)).collect();
        assert_eq!(hidden, [("index.html", None), (".env", Some(Hidden::Dot)), ("draft", Some(Hidden::Server))]);
        assert_eq!(merged[0].owner.as_deref(), Some("riv"));
    }
}
