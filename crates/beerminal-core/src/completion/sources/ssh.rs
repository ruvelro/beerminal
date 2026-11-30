//! SSH hosts, from the user's configuration and known hosts.

use super::Source;
use crate::completion::{Candidate, CandidateKind, Environment};

const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

pub(crate) struct Hosts;

impl Source for Hosts {
    fn candidates(&self, _word: &str, env: &Environment<'_>) -> Vec<Candidate> {
        let Some(home) = env.home else {
            return Vec::new();
        };
        let read = |name: &str| {
            let bytes = env
                .files
                .read(&home.join(".ssh").join(name), MAX_FILE_BYTES)?;
            Some(String::from_utf8_lossy(&bytes).into_owned())
        };
        let configured = read("config")
            .map(|text| config_hosts(&text))
            .unwrap_or_default();
        let known = read("known_hosts")
            .map(|text| known_hosts(&text))
            .unwrap_or_default();
        configured
            .into_iter()
            .map(|host| Candidate::described(host, CandidateKind::Host, "~/.ssh/config"))
            .chain(
                known
                    .into_iter()
                    .map(|host| Candidate::new(host, CandidateKind::Host)),
            )
            .collect()
    }
}

/// Names on `Host` lines, leaving out patterns such as `*.example.com`.
fn config_hosts(config: &str) -> Vec<String> {
    config
        .lines()
        .filter_map(|line| {
            let (keyword, names) = line.trim().split_once(char::is_whitespace)?;
            keyword.eq_ignore_ascii_case("host").then_some(names)
        })
        .flat_map(str::split_whitespace)
        .filter(|name| !name.contains(['*', '?', '!']))
        .map(str::to_owned)
        .collect()
}

/// Host names of `known_hosts` entries. Hashed entries cannot be read and are skipped.
fn known_hosts(file: &str) -> Vec<String> {
    file.lines()
        .filter(|line| !line.starts_with(['#', '|', '@']))
        .filter_map(|line| line.split_whitespace().next())
        .flat_map(|hosts| hosts.split(','))
        .map(|host| {
            // `[host]:port` is how non-standard ports are recorded.
            host.strip_prefix('[')
                .and_then(|rest| rest.split(']').next())
                .unwrap_or(host)
        })
        .filter(|host| !host.is_empty() && !host.starts_with('|'))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_hosts_skip_patterns_and_other_keywords() {
        let config = "Host web db-1\n  HostName 10.0.0.1\nhost *.interno !malo\nHost\tbastion\n";
        assert_eq!(config_hosts(config), ["web", "db-1", "bastion"]);
    }

    #[test]
    fn known_hosts_are_split_and_unbracketed() {
        let file = "github.com,140.82.0.1 ssh-ed25519 AAAA\n[nas.local]:2222 ssh-rsa BBBB\n\
                    |1|abc=|def= ssh-rsa CCCC\n# comentario\n@cert-authority *.x ssh-rsa D\n";
        assert_eq!(known_hosts(file), ["github.com", "140.82.0.1", "nas.local"]);
    }
}
