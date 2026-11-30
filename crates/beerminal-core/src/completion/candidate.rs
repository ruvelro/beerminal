//! A possible completion.

/// What a candidate is; decides its order and how it is inserted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CandidateKind {
    Subcommand,
    Option,
    Command,
    Directory,
    File,
    Variable,
    GitRef,
    Host,
    Target,
    Script,
}

/// One way to complete the word under the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The complete word, unescaped.
    pub text: String,
    pub kind: CandidateKind,
    /// A short explanation shown next to it, if there is one.
    pub description: Option<String>,
}

impl Candidate {
    #[must_use]
    pub fn new(text: impl Into<String>, kind: CandidateKind) -> Self {
        Self {
            text: text.into(),
            kind,
            description: None,
        }
    }

    #[must_use]
    pub fn described(text: impl Into<String>, kind: CandidateKind, description: &str) -> Self {
        Self {
            text: text.into(),
            kind,
            description: Some(description.to_owned()),
        }
    }

    /// Whether more of the same word is expected after it (a directory is
    /// followed by its contents), so no space should be added.
    #[must_use]
    pub fn continues(&self) -> bool {
        self.kind == CandidateKind::Directory
    }
}
