//! Where Beerminal's versions are published: the releases of its
//! repository on GitHub.

use beerminal_core::ports::UpdateChecker;

use crate::http::get_json;

const LATEST: &str = "https://api.github.com/repos/ruvelro/beerminal/releases/latest";
/// A version name is short; anything longer is not one.
const MAX_NAME: usize = 32;

/// Asks GitHub for the latest release. Nothing about the user or the
/// machine is sent beyond what any request carries.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitHubReleases;

impl UpdateChecker for GitHubReleases {
    fn latest_release(&self) -> Option<String> {
        let headers = [
            ("Accept", "application/vnd.github+json".to_owned()),
            // GitHub refuses requests that do not say what they come from.
            ("User-Agent", "beerminal".to_owned()),
        ];
        let response = get_json(LATEST, &headers).ok()?;
        let name = response.body.get("tag_name")?.as_str()?;
        let plain = name.len() <= MAX_NAME
            && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-');
        (response.status == 200 && plain).then(|| name.to_owned())
    }
}
