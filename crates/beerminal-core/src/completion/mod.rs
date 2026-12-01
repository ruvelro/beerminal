//! Tab completion of the command line.
//!
//! [`complete`] analyses the line, asks the sources that apply to the word
//! under the cursor and returns ranked candidates. Each source lives in its
//! own file under `sources` and only depends on the ports in [`Environment`].

mod candidate;
mod engine;
mod environment;
mod escape;
mod inline;
mod matching;
mod menu;
mod request;
mod signature_data;
mod signatures;
mod sources;
#[cfg(test)]
pub(crate) mod test_support;

pub use candidate::{Candidate, CandidateKind};
pub use engine::{complete, Completion};
pub use environment::Environment;
pub use inline::inline_suggestion;
pub use menu::{CompletionMenu, Edit, MenuAction, MenuOutcome};
pub use request::{Request, WordPosition};
pub use signatures::subcommand_names;
