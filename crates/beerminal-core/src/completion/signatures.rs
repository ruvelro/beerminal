//! What well-known commands expect as arguments.

use super::signature_data::SPECS;

/// The kind of thing an argument is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArgKind {
    Files,
    Directories,
    GitRefs,
    /// First a remote, then a branch or tag (`git push origin main`).
    GitRemoteThenRefs,
    Hosts,
    HostsAndFiles,
    MakeTargets,
    NpmScripts,
    Commands,
}

/// A subcommand such as `git commit`.
#[derive(Debug)]
pub(super) struct Subcommand {
    pub name: &'static str,
    pub about: &'static str,
    pub args: ArgKind,
}

/// What is known about one command.
#[derive(Debug)]
pub(super) struct Spec {
    pub names: &'static [&'static str],
    pub subcommands: &'static [Subcommand],
    /// Options as `(name, description)`.
    pub options: &'static [(&'static str, &'static str)],
    /// What arguments are when no subcommand says otherwise.
    pub args: ArgKind,
}

pub(super) fn spec_for(command: &str) -> Option<&'static Spec> {
    // A command given with a path (`/usr/bin/git`) is known by its file name.
    let name = command.rsplit('/').next().unwrap_or(command);
    SPECS.iter().find(|spec| spec.names.contains(&name))
}

/// The subcommands known for `command`; `None` if it has none on record.
#[must_use]
pub fn subcommand_names(command: &str) -> Option<Vec<&'static str>> {
    let spec = spec_for(command).filter(|spec| !spec.subcommands.is_empty())?;
    Some(spec.subcommands.iter().map(|subcommand| subcommand.name).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_found_by_name_or_path() {
        assert!(spec_for("git").is_some());
        assert!(spec_for("/opt/homebrew/bin/git").is_some());
        assert!(spec_for("scp").is_some_and(|spec| spec.args == ArgKind::HostsAndFiles));
        assert!(spec_for("nonexistent-tool").is_none());
    }

    #[test]
    fn the_tables_are_well_formed() {
        for spec in SPECS {
            assert!(!spec.names.is_empty());
            for sub in spec.subcommands {
                assert!(!sub.name.is_empty() && !sub.name.contains(' '), "{:?}", sub.name);
            }
            for (option, _) in spec.options {
                assert!(option.starts_with('-'), "{option}");
            }
        }
    }
}
