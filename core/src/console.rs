//! What is special about the disk of a console: where things are, and what its numbers mean.
//! Everything here is read with the rights that the server gives, and nothing is changed.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use crate::error::Result;
use crate::model::{Kind, join};
use crate::remote::{Progress, Remote};
use crate::sfo;

/// A folder worth knowing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spot {
    pub id: &'static str,
    pub path: String,
    /// Whose folder it is, when each account of the console has one.
    pub user: Option<String>,
}

const SPOTS: &[(&str, &str)] = &[
    ("data", "/data"),
    ("goldhen", "/data/GoldHEN"),
    ("apollo", "/data/apollo"),
    ("homebrew", "/data/homebrew"),
    ("games", "/user/app"),
    ("patches", "/user/patch"),
    ("dlc", "/user/addcont"),
    ("captures", "/user/av_contents"),
    ("pictures", "/user/appmeta"),
    ("sandbox", "/mnt/sandbox"),
    ("databases", "/system_data/priv/mms"),
    ("settings", "/system_data/priv"),
    ("ext", "/mnt/ext0"),
    ("ext", "/mnt/ext1"),
];

const USERS: &str = "/user/home";
const OF_A_USER: &[(&str, &str)] =
    &[("saves", "savedata"), ("saves5", "savedata_prospero"), ("trophies", "trophy"), ("trophies", "trophy2")];

/// Where the consoles keep the description of each game.
const META: &[&str] = &[
    "/system_data/priv/appmeta/{}/param.sfo",
    "/user/appmeta/{}/param.sfo",
    "/system_data/priv/appmeta/external/{}/param.sfo",
    "/user/appmeta/{}/param.json",
    "/system_data/priv/appmeta/{}/param.json",
    "/user/app/{}/param.sfo",
];

/// A description takes a few kilobytes. Something bigger is something else.
const LARGEST: u64 = 256 << 10;

/// `CUSA01234`, `PPSA01234`, `NPXS20001`.
pub fn title_id(name: &str) -> Option<&str> {
    let id = name.get(..9)?;
    let (letters, digits) = id.split_at(4);
    let alone = name[9..].chars().next().is_none_or(|next| !next.is_ascii_alphanumeric());
    (alone && letters.bytes().all(|b| b.is_ascii_uppercase()) && digits.bytes().all(|b| b.is_ascii_digit()))
        .then_some(id)
}

/// The number of an account, such as `1a2b3c4d`.
fn is_user(name: &str) -> bool {
    name.len() == 8 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

async fn small_file(remote: &mut Remote, path: &str) -> Result<Option<Vec<u8>>> {
    match remote.stat(path).await {
        Ok(Some(entry)) if entry.kind == Kind::File && entry.size <= LARGEST => {}
        Err(error) if error.is_connection() => return Err(error),
        _ => return Ok(None),
    }
    let mut bytes = Vec::new();
    match remote.download(path, 0, &mut bytes, &Progress::default()).await {
        Err(error) if error.is_connection() => Err(error),
        read => Ok(read.is_ok().then_some(bytes)),
    }
}

async fn names_in(remote: &mut Remote, dir: &str) -> Result<Vec<String>> {
    match remote.list(dir).await {
        Err(error) if error.is_connection() => Err(error),
        list => Ok(list.unwrap_or_default().into_iter().map(|entry| entry.name).collect()),
    }
}

async fn user_name(remote: &mut Remote, id: &str) -> Result<Option<String>> {
    let bytes = small_file(remote, &format!("{USERS}/{id}/username.dat")).await?;
    let name = bytes.map(|bytes| {
        let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end.min(32)]).trim().to_owned()
    });
    Ok(name.filter(|name| !name.is_empty()))
}

/// The folders of this console that exist for real, asked one by one.
pub async fn spots(remote: &mut Remote) -> Result<Vec<Spot>> {
    let mut out = Vec::new();
    for user in names_in(remote, USERS).await?.into_iter().filter(|name| is_user(name)) {
        let name = user_name(remote, &user).await?.unwrap_or_else(|| user.clone());
        for (id, folder) in OF_A_USER {
            let path = format!("{USERS}/{user}/{folder}");
            if is_folder(remote, &path).await? {
                out.push(Spot { id, path, user: Some(name.clone()) });
            }
        }
    }
    let keys = (0..8).map(|number| ("usb", format!("/mnt/usb{number}")));
    for (id, path) in SPOTS.iter().map(|(id, path)| (*id, (*path).to_owned())).chain(keys) {
        if is_folder(remote, &path).await? {
            out.push(Spot { id, path, user: None });
        }
    }
    Ok(out)
}

async fn is_folder(remote: &mut Remote, path: &str) -> Result<bool> {
    match remote.stat(path).await {
        Err(error) if error.is_connection() => Err(error),
        found => Ok(found.ok().flatten().is_some_and(|entry| entry.kind == Kind::Dir)),
    }
}

/// What the numbers of these folders mean: the name of the game or of the account.
pub async fn labels(remote: &mut Remote, dir: &str, names: &[String]) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for name in names {
        if dir.trim_end_matches('/') == USERS && is_user(name) {
            out.extend(user_name(remote, name).await?.map(|user| (name.clone(), user)));
        }
        let Some(id) = title_id(name).filter(|id| !out.contains_key(*id)) else { continue };
        for place in META {
            let Some(bytes) = small_file(remote, &place.replace("{}", id)).await? else { continue };
            if let Some(title) = sfo::title(&bytes) {
                out.insert(id.to_owned(), title);
                break;
            }
        }
    }
    Ok(out)
}

/// The names that a console may keep for itself in this folder.
pub async fn usual_names(remote: &mut Remote, dir: &str) -> Result<Vec<String>> {
    let dir = dir.trim_end_matches('/');
    let parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    let fixed: &str = match parts[..] {
        [] => {
            "data user system system_data system_ex mnt preinst preinst2 update hostapp host usb adm app_tmp dev \
             eap_user eap_vsh"
        }
        ["mnt"] => "usb0 usb1 usb2 usb3 usb4 usb5 usb6 usb7 ext0 ext1 sandbox disc pfs shadowmnt",
        ["user"] => {
            "app patch addcont appmeta home data license trophy bgft settings system temp av_contents common download \
             package theme cache webkit"
        }
        ["user", "home", _] => {
            "savedata savedata_meta savedata_prospero savedata_prospero_meta trophy trophy2 username.dat localuser.dat \
             np.dat config.dat webbrowser friends notification"
        }
        ["user", "home", _, "trophy" | "trophy2"] => "conf data db nobackup",
        ["system_data"] => "priv savedata common playgo game",
        ["system_data", "priv"] => "mms appmeta home license activation error settings bgft cache theme",
        ["system_data", "priv", "mms"] => "app.db addcont.db av_content_bg.db appinfo.db notification.db",
        ["data"] => "GoldHEN apollo homebrew pkg self etaHEN cheats itemzflow plugins payloads .rivftp-trash",
        ["data", "GoldHEN"] => "config.ini cheats plugins plugins.ini patches logs payloads settings.ini",
        ["mnt", _] => {
            "PS4 PS5 pkg PKG GoldHEN payload.bin goldhen.bin apollo homebrew .rivftp-trash .Trashes .fseventsd"
        }
        _ => "sce_sys param.sfo param.json icon0.png pic0.png pic1.png eboot.bin app.pkg app.json patch.pkg keystone",
    };
    let mut out: Vec<String> = fixed.split_whitespace().map(str::to_owned).collect();
    // A game that shows in one of these folders may also be here, without being listed.
    if matches!(parts[..], ["user", _] | ["user", "home", _, _] | ["system_data", "priv", "appmeta"] | ["mnt", _, _]) {
        let mut games = HashSet::new();
        for place in ["/user/app", "/user/appmeta", "/system_data/priv/appmeta"] {
            for name in names_in(remote, place).await? {
                if title_id(&name).is_some() && games.insert(name.clone()) {
                    out.push(name);
                }
            }
        }
    }
    Ok(out)
}

/// Where the picture of a game is, from the first place to try to the last.
pub fn icons(id: &str) -> [String; 3] {
    ["/user/appmeta", "/user/appmeta/external", "/system_data/priv/appmeta"]
        .map(|place| join(&join(place, id), "icon0.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_of_games() {
        assert_eq!(title_id("CUSA01234"), Some("CUSA01234"));
        assert_eq!(title_id("CUSA01234_01.09.json"), Some("CUSA01234"));
        for name in ["CUSA0123", "cusa01234", "CUSA012345", "CUSA0123é", "é", "index.html"] {
            assert_eq!(title_id(name), None, "{name}");
        }
        assert!(is_user("1a2B3c4d") && !is_user("savedata") && !is_user("1a2b3c4d5"));
    }
}
