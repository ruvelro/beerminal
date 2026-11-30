//! Shell integration: the scripts and the environment that loads them.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use beerminal_core::shell::SessionNonce;

const ZSH_BOOTSTRAP: &str = include_str!("../assets/zshenv");
const ZSH_INTEGRATION: &str = include_str!("../assets/beerminal.zsh");
const ZSH_BOOTSTRAP_NAME: &str = ".zshenv";
const ZSH_INTEGRATION_NAME: &str = "beerminal.zsh";

/// The files (name, contents) that must exist in the integration directory.
#[must_use]
pub fn integration_files() -> [(&'static str, &'static str); 2] {
    [
        (ZSH_BOOTSTRAP_NAME, ZSH_BOOTSTRAP),
        (ZSH_INTEGRATION_NAME, ZSH_INTEGRATION),
    ]
}

/// Where the integration files were installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationPaths {
    /// Directory holding the files returned by [`integration_files`].
    pub directory: PathBuf,
    /// The user's own `ZDOTDIR`, if they have one, to be restored by the bootstrap.
    pub user_zdotdir: Option<String>,
}

impl IntegrationPaths {
    /// Environment that makes zsh load the integration with `nonce`.
    pub(crate) fn zsh_environment(&self, nonce: &SessionNonce) -> Vec<(String, String)> {
        let path = |name: &str| self.directory.join(name).to_string_lossy().into_owned();
        let mut env = vec![
            (
                "ZDOTDIR".to_owned(),
                self.directory.to_string_lossy().into_owned(),
            ),
            (
                "BEERMINAL_ZSH_INTEGRATION".to_owned(),
                path(ZSH_INTEGRATION_NAME),
            ),
            ("BEERMINAL_NONCE".to_owned(), nonce.as_str().to_owned()),
        ];
        if let Some(user_dir) = &self.user_zdotdir {
            env.push(("BEERMINAL_USER_ZDOTDIR".to_owned(), user_dir.clone()));
        }
        env
    }
}

/// Whether `program` is a shell we have an integration for.
pub(crate) fn supports_integration(program: &str) -> bool {
    program.rsplit('/').next() == Some("zsh")
}

/// A fresh nonce from the system's random source.
pub(crate) fn random_nonce() -> std::io::Result<SessionNonce> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(SessionNonce::from_random(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_zsh_is_integrated() {
        assert!(supports_integration("/bin/zsh"));
        assert!(supports_integration("/opt/homebrew/bin/zsh"));
        assert!(!supports_integration("/bin/bash"));
        assert!(!supports_integration("/usr/local/bin/zsh-wrapper"));
    }

    #[test]
    fn nonces_are_random() {
        assert_ne!(random_nonce().unwrap(), random_nonce().unwrap());
    }

    #[test]
    fn environment_points_zsh_at_the_bootstrap() {
        let paths = IntegrationPaths {
            directory: PathBuf::from("/data/shell"),
            user_zdotdir: Some("/home/me/.zsh".to_owned()),
        };
        let nonce = SessionNonce::from_random([3; 16]);
        let env = paths.zsh_environment(&nonce);
        let get = |name: &str| {
            env.iter()
                .find(|(key, _)| key == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("ZDOTDIR"), Some("/data/shell"));
        assert_eq!(
            get("BEERMINAL_ZSH_INTEGRATION"),
            Some("/data/shell/beerminal.zsh")
        );
        assert_eq!(get("BEERMINAL_USER_ZDOTDIR"), Some("/home/me/.zsh"));
        assert_eq!(get("BEERMINAL_NONCE"), Some(nonce.as_str()));
    }
}
