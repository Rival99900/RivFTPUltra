//! `param.sfo`, the small file where consoles keep the name of a game or of a save.

use serde_json::{Value, json};

const MAGIC: &[u8] = b"\0PSF";

/// The fields of the file, in their order. `None` when it is something else, or damaged.
pub fn read(bytes: &[u8]) -> Option<Vec<(String, Value)>> {
    // Installed games have a header in front of it.
    let start = [0, 0x800].into_iter().find(|&at| bytes.get(at..at + 4) == Some(MAGIC))?;
    let bytes = &bytes[start..];
    let short = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    let (keys, data, count) = (long(8)?, long(12)?, long(16)?);
    let text = |bytes: &[u8]| {
        let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).into_owned()
    };
    let mut out = Vec::new();
    for index in 0..count.min(256) {
        let at = 20 + index * 16;
        let (key, format, length) = (short(at)? as usize, short(at + 2)?, long(at + 4)?);
        let value_at = data.checked_add(long(at + 12)?)?;
        let key = text(bytes.get(keys.checked_add(key)?..)?);
        let value = bytes.get(value_at..value_at.checked_add(length)?)?;
        out.push((
            key,
            match format {
                0x0404 => json!(u32::from_le_bytes(value.get(..4)?.try_into().ok()?)),
                0x0204 => json!(text(value)),
                _ => json!(value.iter().take(64).map(|byte| format!("{byte:02x}")).collect::<String>()),
            },
        ));
    }
    Some(out)
}

/// The name of the game, from a `param.sfo` or from the `param.json` of a PS5.
pub fn title(bytes: &[u8]) -> Option<String> {
    let name = if let Some(fields) = read(bytes) {
        fields.into_iter().find(|(key, _)| key == "TITLE")?.1.as_str()?.to_owned()
    } else {
        let json: Value = serde_json::from_slice(bytes).ok()?;
        let texts = &json["localizedParameters"];
        texts[texts["defaultLanguage"].as_str()?]["titleName"].as_str()?.to_owned()
    };
    // Some names are written on two lines.
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Builds a file with the same layout as the real ones.
    pub fn make(fields: &[(&str, u16, &[u8])]) -> Vec<u8> {
        let (mut index, mut keys, mut data) = (Vec::new(), Vec::new(), Vec::new());
        for (key, format, value) in fields {
            index.extend((keys.len() as u16).to_le_bytes());
            index.extend(format.to_le_bytes());
            for number in [value.len(), value.len(), data.len()] {
                index.extend((number as u32).to_le_bytes());
            }
            keys.extend(key.as_bytes());
            keys.push(0);
            data.extend(*value);
        }
        let mut out = b"\0PSF\x01\x01\0\0".to_vec();
        for number in [20 + index.len(), 20 + index.len() + keys.len(), fields.len()] {
            out.extend((number as u32).to_le_bytes());
        }
        [out, index, keys, data].concat()
    }

    #[test]
    fn the_name_of_a_game() {
        let file = make(&[("APP_TYPE", 0x0404, &[1, 0, 0, 0]), ("TITLE", 0x0204, b"The\n Demo\0")]);
        assert_eq!(read(&file).unwrap()[0], ("APP_TYPE".into(), json!(1)));
        assert_eq!(title(&file).unwrap(), "The Demo");
        assert_eq!(title(&[vec![0xff; 0x800], file].concat()).unwrap(), "The Demo");
        let json = br#"{"localizedParameters":{"defaultLanguage":"fr-FR","fr-FR":{"titleName":"Le jeu"}}}"#;
        assert_eq!(title(json).unwrap(), "Le jeu");
    }

    #[test]
    fn a_damaged_file_is_refused_quietly() {
        let file = make(&[("TITLE", 0x0204, b"Demo\0")]);
        for end in 0..file.len() {
            title(&file[..end]);
        }
        let mut wild = file;
        wild[8..20].fill(0xff);
        assert_eq!(read(&wild), None);
        assert_eq!(title(b"hello"), None);
    }
}
