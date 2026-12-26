//! Brings the servers of `~/.ssh/config`, where people who use a terminal already have them.

use std::path::{Path, PathBuf};

use crate::model::{Profile, Protocol};

pub fn default_file() -> Option<PathBuf> {
    Some(crate::local::home().join(".ssh/config")).filter(|path| path.is_file())
}

/// The names of a `Host` line, and what it sets.
type Block = (Vec<String>, Vec<(String, String)>);

/// Each host with the alias of the server it goes through. Patterns such as `*.lan` are not
/// servers, but what they set applies to the hosts that match.
pub fn read(text: &str, home: &Path) -> Vec<(Profile, Option<String>)> {
    let mut blocks: Vec<Block> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let Some((key, value)) = line.split_once([' ', '\t', '=']) else { continue };
        let (key, value) = (key.to_lowercase(), value.trim_matches([' ', '\t', '=', '"']).to_owned());
        match key.as_str() {
            "host" => blocks.push((value.split_whitespace().map(str::to_owned).collect(), Vec::new())),
            // Conditions are not evaluated: what they set is ignored.
            "match" => blocks.push((Vec::new(), Vec::new())),
            _ => {
                if let Some(block) = blocks.last_mut() {
                    block.1.push((key, value));
                }
            }
        }
    }
    let plain = |name: &&String| !name.contains(['*', '?', '!']);
    let aliases: Vec<String> = blocks.iter().flat_map(|(names, _)| names.iter().filter(plain).cloned()).collect();
    aliases
        .into_iter()
        .map(|alias| {
            // The first value found wins, like in OpenSSH.
            let find = |key: &str| {
                blocks
                    .iter()
                    .filter(|(names, _)| names.iter().any(|name| fits(name, &alias)))
                    .find_map(|(_, values)| values.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone()))
            };
            let key_file = find("identityfile").map_or_else(String::new, |path| match path.strip_prefix("~/") {
                // Piece by piece, so that Windows gets its own separators.
                Some(rest) => rest.split('/').fold(home.to_owned(), |path, part| path.join(part)).display().to_string(),
                None => path,
            });
            let profile = Profile {
                host: find("hostname").unwrap_or_else(|| alias.clone()).replace("%h", &alias),
                port: find("port").and_then(|port| port.parse().ok()).unwrap_or(0),
                user: find("user").unwrap_or_default(),
                save_password: false,
                protocol: Protocol::Sftp,
                template: "ssh".into(),
                name: alias.clone(),
                key_file,
                ..Default::default()
            };
            let jump = find("proxyjump").filter(|jump| jump != "none");
            (profile, jump.map(|jump| jump.split(',').next().unwrap_or("").to_owned()))
        })
        .collect()
}

fn fits(pattern: &str, alias: &str) -> bool {
    if pattern.contains(['*', '?']) { crate::tools::matches(pattern, alias) } else { pattern == alias }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_defaults_and_jumps() {
        let text = "# mine\nHost gate\n  HostName gate.example.org\n  User riv\n\nHost web *.lan\n\tHostname=10.0.0.5\n\tPort 2222\n\tProxyJump gate\n\tIdentityFile ~/.ssh/web\n\nHost *\n  User admin\n";
        let found = read(text, Path::new("/home/riv"));
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].0.name.as_str(), found[0].0.host.as_str(), found[0].0.user.as_str()),
            ("gate", "gate.example.org", "riv")
        );
        let (web, jump) = &found[1];
        assert_eq!((web.host.as_str(), web.port, web.user.as_str()), ("10.0.0.5", 2222, "admin"));
        // Compared as paths: Windows writes them with other separators.
        assert_eq!((Path::new(&web.key_file), jump.as_deref()), (Path::new("/home/riv/.ssh/web"), Some("gate")));
    }
}
