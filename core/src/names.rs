//! File names travel as bytes. Most servers use UTF-8, old ones do not, and some mix both.
//! The book remembers the exact bytes behind every name that is not valid UTF-8, so a file
//! listed as `café.txt` can be opened, renamed or deleted whatever its real encoding.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::error::{Error, Result};

#[derive(Clone, Default)]
pub struct NameBook(Arc<Mutex<HashMap<String, Vec<u8>>>>);

impl NameBook {
    pub fn decode(&self, bytes: &[u8]) -> String {
        if let Ok(text) = std::str::from_utf8(bytes) {
            return text.to_owned();
        }
        let text: String = bytes.iter().map(|&b| latin(b)).collect();
        self.0.lock().unwrap().insert(text.clone(), bytes.to_vec());
        text
    }

    /// Encodes a path one name at a time. Line breaks are refused: they would let a file
    /// name slip a second command to the server.
    pub fn encode(&self, path: &str) -> Result<Vec<u8>> {
        if path.contains(['\r', '\n', '\0']) {
            return Err(Error::new("bad_name", path));
        }
        let book = self.0.lock().unwrap();
        let mut out = Vec::with_capacity(path.len());
        for (index, part) in path.split('/').enumerate() {
            if index > 0 {
                out.push(b'/');
            }
            match book.get(part) {
                Some(bytes) => out.extend_from_slice(bytes),
                None => out.extend_from_slice(part.as_bytes()),
            }
        }
        Ok(out)
    }
}

/// Windows-1252, which is Latin-1 with the curly quotes and the euro sign.
fn latin(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    if (0x80..0xa0).contains(&byte) { HIGH[usize::from(byte - 0x80)] } else { char::from(byte) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_encodings_keep_their_bytes() {
        let book = NameBook::default();
        assert_eq!(book.decode(b"caf\xe9.txt"), "café.txt");
        assert_eq!(book.encode("/logs/café.txt").unwrap(), b"/logs/caf\xe9.txt");
        assert_eq!(book.encode("/logs/été.txt").unwrap(), "/logs/été.txt".as_bytes());
    }

    #[test]
    fn a_name_cannot_carry_a_command() {
        assert_eq!(NameBook::default().encode("a\r\nDELE b").unwrap_err().code, "bad_name");
    }
}
