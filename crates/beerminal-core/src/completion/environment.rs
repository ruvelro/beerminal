//! What completion sources may look at.

use std::collections::HashSet;
use std::path::Path;

use crate::ports::FileSystem;

/// The shell's situation, as far as completion needs to know it.
pub struct Environment<'a> {
    /// The shell's working directory.
    pub cwd: Option<&'a str>,
    pub home: Option<&'a Path>,
    pub files: &'a dyn FileSystem,
    /// Names the shell accepts as commands.
    pub commands: &'a HashSet<String>,
    /// Names of the shell's variables.
    pub variables: &'a [String],
}

impl std::fmt::Debug for Environment<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Environment")
            .field("cwd", &self.cwd)
            .finish_non_exhaustive()
    }
}
