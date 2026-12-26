//! Brings the servers saved in FileZilla, so nobody has to type them again.

use std::path::PathBuf;

use base64::Engine;
use roxmltree::{Document, Node};

use crate::error::{Error, Result};
use crate::model::{Profile, Protocol};

pub fn default_file() -> Option<PathBuf> {
    let places = [
        dirs::config_dir().map(|dir| dir.join("FileZilla/sitemanager.xml")),
        dirs::home_dir().map(|dir| dir.join(".config/filezilla/sitemanager.xml")),
        dirs::home_dir().map(|dir| dir.join(".filezilla/sitemanager.xml")),
    ];
    places.into_iter().flatten().find(|path| path.is_file())
}

/// Each site with its password, when FileZilla did not lock it with a master password.
pub fn read(xml: &str) -> Result<Vec<(Profile, Option<String>)>> {
    let document = Document::parse(xml).map_err(|error| Error::new("bad_file", error.to_string()))?;
    Ok(document.descendants().filter(|node| node.has_tag_name("Server")).filter_map(site).collect())
}

fn site(node: Node<'_, '_>) -> Option<(Profile, Option<String>)> {
    let child = |name: &str| node.children().find(|child| child.has_tag_name(name));
    let text = |name: &str| child(name).and_then(|child| child.text()).unwrap_or("").trim().to_owned();
    let host = text("Host");
    if host.is_empty() {
        return None;
    }
    let protocol = match text("Protocol").as_str() {
        "1" => Protocol::Sftp,
        "3" => Protocol::FtpsImplicit,
        "4" => Protocol::Ftps,
        "6" => Protocol::Ftp,
        "0" | "" => Protocol::Auto,
        // Cloud storage of FileZilla Pro.
        _ => return None,
    };
    let password = child("Pass").and_then(|pass| {
        let raw = pass.text()?;
        match pass.attribute("encoding") {
            Some("base64") => {
                let bytes = base64::engine::general_purpose::STANDARD.decode(raw.trim()).ok()?;
                String::from_utf8(bytes).ok()
            }
            Some(_) => None,
            None => Some(raw.to_owned()),
        }
    });
    let name = text("Name");
    let mut profile = Profile {
        name: if name.is_empty() { host.clone() } else { name },
        template: if protocol == Protocol::Sftp { "ssh" } else { "website" }.into(),
        protocol,
        port: text("Port").parse().unwrap_or(0),
        user: text("User"),
        key_file: text("Keyfile"),
        remote_dir: remote_dir(&text("RemoteDir")),
        local_dir: text("LocalDir"),
        active: text("PasvMode") == "MODE_ACTIVE",
        save_password: password.is_some(),
        host,
        ..Default::default()
    };
    if profile.looks_like_console() {
        // Console servers are simple: no encryption, and few connections at once.
        profile.template = "console".into();
        profile.parallel = 1;
        if profile.protocol == Protocol::Auto {
            profile.protocol = Protocol::Ftp;
        }
    }
    Some((profile, password))
}

/// FileZilla writes `1 0 3 var 3 www` for `/var/www`: each name after its length.
fn remote_dir(text: &str) -> String {
    let mut rest = text.splitn(3, ' ').nth(2).unwrap_or("");
    let mut out = String::new();
    while let Some((length, tail)) = rest.split_once(' ') {
        let Some(name) = length.parse().ok().and_then(|length: usize| tail.get(..length)) else { break };
        out.push('/');
        out.push_str(name);
        rest = tail[name.len()..].trim_start();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_and_passwords() {
        let xml = r#"<?xml version="1.0"?><FileZilla3><Servers><Folder>Work
          <Server><Host>ftp.example.org</Host><Port>21</Port><Protocol>0</Protocol><User>riv</User>
            <Pass encoding="base64">czNjcmV0</Pass><Name>My site</Name><RemoteDir>1 0 3 var 6 my www</RemoteDir></Server>
          <Server><Host>ssh.example.org</Host><Port>2222</Port><Protocol>1</Protocol><User>a</User>
            <Pass encoding="crypt" pubkey="x">zzz</Pass></Server></Folder></Servers></FileZilla3>"#;
        let sites = read(xml).unwrap();
        assert_eq!(sites.len(), 2);
        assert_eq!((sites[0].0.name.as_str(), sites[0].1.as_deref()), ("My site", Some("s3cret")));
        assert_eq!(sites[0].0.remote_dir, "/var/my www");
        assert_eq!((sites[1].0.protocol, sites[1].0.port, &sites[1].1), (Protocol::Sftp, 2222, &None));
    }
}
