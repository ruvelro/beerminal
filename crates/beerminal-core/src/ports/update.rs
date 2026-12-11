//! Port for finding out whether there is a newer version to install.

/// Asks where versions are published. It is only asked when the user has
/// turned the check on: it is the one thing Beerminal sends on its own.
pub trait UpdateChecker: Send + Sync {
    /// The name of the latest published version (`v0.2.0`), or `None` if
    /// it cannot be known now.
    fn latest_release(&self) -> Option<String>;
}

/// For when nothing is ever asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoUpdates;

impl UpdateChecker for NoUpdates {
    fn latest_release(&self) -> Option<String> {
        None
    }
}

/// The version named by `latest` if it comes after `current`, as it is
/// shown (`0.2.0`). Names that are not three numbers are never newer.
#[must_use]
pub fn newer_version(current: &str, latest: &str) -> Option<String> {
    let latest = latest.trim().trim_start_matches('v');
    (numbers(latest)? > numbers(current.trim().trim_start_matches('v'))?).then(|| latest.to_owned())
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| part.parse::<u32>().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_later_version_is_news() {
        assert_eq!(newer_version("0.1.0", "v0.2.0").as_deref(), Some("0.2.0"));
        assert_eq!(newer_version("0.9.9", "0.10.0").as_deref(), Some("0.10.0"));
        assert_eq!(newer_version("0.2.0", "v0.2.0"), None);
        assert_eq!(newer_version("1.0.0", "v0.9.0"), None);
    }

    #[test]
    fn names_that_are_not_versions_are_ignored() {
        for odd in ["", "latest", "v1.2", "1.2.3.4", "1.2.x", "v1.2.3-beta", "\u{1b}[31m9.9.9"] {
            assert_eq!(newer_version("0.1.0", odd), None, "{odd:?}");
        }
        assert_eq!(newer_version("dev", "v9.9.9"), None);
    }
}
