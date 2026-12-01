//! Tests of `editor`.

use super::*;
use crate::history::HistoryEntry;

fn history(commands: &[&str]) -> HistoryList {
    HistoryList::new(commands.iter().map(|command| HistoryEntry::new(command)).collect())
}

fn typed(editor: &mut LineEditor, text: &str, history: &HistoryList) {
    for ch in text.chars() {
        editor.apply(EditorCommand::Insert(ch.to_string()), history);
    }
}

#[test]
fn submit_returns_the_line_and_resets() {
    let (mut editor, history) = (LineEditor::default(), history(&[]));
    typed(&mut editor, "ls -la", &history);
    assert_eq!(
        editor.apply(EditorCommand::Submit, &history),
        EditorOutcome::Submit("ls -la".into())
    );
    assert!(editor.buffer().is_empty());
    assert_eq!(editor.apply(EditorCommand::Submit, &history), EditorOutcome::Submit(String::new()));
}

#[test]
fn incomplete_lines_continue_instead_of_running() {
    let (mut editor, history) = (LineEditor::default(), history(&[]));
    typed(&mut editor, "echo 'hola", &history);
    assert_eq!(editor.apply(EditorCommand::Submit, &history), EditorOutcome::Changed);
    typed(&mut editor, "mundo'", &history);
    let expected = EditorOutcome::Submit("echo 'hola\nmundo'".into());
    assert_eq!(editor.apply(EditorCommand::Submit, &history), expected);
}

#[test]
fn up_and_down_browse_matching_history() {
    let history = history(&["git push", "ls", "git pull", "git status"]);
    let mut editor = LineEditor::default();
    typed(&mut editor, "git", &history);
    editor.apply(EditorCommand::Up, &history);
    assert_eq!(editor.buffer().text(), "git push");
    editor.apply(EditorCommand::Up, &history);
    assert_eq!(editor.buffer().text(), "git pull");
    editor.apply(EditorCommand::Up, &history);
    editor.apply(EditorCommand::Up, &history);
    assert_eq!(editor.buffer().text(), "git status", "stops at the oldest match");
    editor.apply(EditorCommand::Down, &history);
    editor.apply(EditorCommand::Down, &history);
    editor.apply(EditorCommand::Down, &history);
    assert_eq!(editor.buffer().text(), "git", "back to what was typed");
    assert_eq!(editor.apply(EditorCommand::Down, &history), EditorOutcome::Unchanged);
}

#[test]
fn browsing_with_nothing_typed_walks_the_whole_history() {
    let history = history(&["b", "a"]);
    let mut editor = LineEditor::default();
    editor.apply(EditorCommand::Up, &history);
    editor.apply(EditorCommand::Up, &history);
    assert_eq!(editor.buffer().text(), "a");
    assert_eq!(
        editor.apply(EditorCommand::Up, &LineEditor::default_history()),
        EditorOutcome::Changed
    );
}

#[test]
fn suggestion_is_offered_and_accepted() {
    let history = history(&["git push origin main"]);
    let mut editor = LineEditor::default();
    typed(&mut editor, "git p", &history);
    assert_eq!(editor.suggestion(&history), Some("ush origin main"));
    editor.apply(EditorCommand::WordRight, &history);
    assert_eq!(editor.buffer().text(), "git push");
    editor.apply(EditorCommand::Right, &history);
    assert_eq!(editor.buffer().text(), "git push origin", "one argument per press");
    editor.apply(EditorCommand::Right, &history);
    assert_eq!(editor.buffer().text(), "git push origin main");
    assert_eq!(editor.suggestion(&history), None);
}

#[test]
fn right_takes_a_whole_path_and_end_takes_everything() {
    let history = history(&["ls -la src/app/main.rs --color"]);
    let mut editor = LineEditor::default();
    typed(&mut editor, "ls -la s", &history);
    editor.apply(EditorCommand::Right, &history);
    assert_eq!(editor.buffer().text(), "ls -la src/app/main.rs");
    let mut whole = LineEditor::default();
    typed(&mut whole, "ls", &history);
    whole.apply(EditorCommand::LineEnd, &history);
    assert_eq!(whole.buffer().text(), "ls -la src/app/main.rs --color");
}

#[test]
fn no_suggestion_when_the_cursor_is_not_at_the_end() {
    let history = history(&["git push"]);
    let mut editor = LineEditor::default();
    typed(&mut editor, "git", &history);
    editor.apply(EditorCommand::Left, &history);
    assert_eq!(editor.suggestion(&history), None);
    assert_eq!(editor.apply(EditorCommand::Right, &history), EditorOutcome::Changed);
    assert_eq!(editor.buffer().text(), "git");
}

#[test]
fn undo_and_redo_group_typed_words() {
    let (mut editor, history) = (LineEditor::default(), history(&[]));
    typed(&mut editor, "git status", &history);
    editor.apply(EditorCommand::Undo, &history);
    assert_eq!(editor.buffer().text(), "git ");
    editor.apply(EditorCommand::Undo, &history);
    assert_eq!(editor.buffer().text(), "");
    assert_eq!(editor.apply(EditorCommand::Undo, &history), EditorOutcome::Unchanged);
    editor.apply(EditorCommand::Redo, &history);
    editor.apply(EditorCommand::Redo, &history);
    assert_eq!(editor.buffer().text(), "git status");
    editor.apply(EditorCommand::DeleteWordBack, &history);
    editor.apply(EditorCommand::Undo, &history);
    assert_eq!(editor.buffer().text(), "git status");
}

#[test]
fn removing_the_browsed_entry_shows_the_next_one() {
    let mut history = history(&["secreto 1", "secreto 2", "ls"]);
    let mut editor = LineEditor::default();
    typed(&mut editor, "sec", &history);
    editor.apply(EditorCommand::Up, &history);
    let outcome = editor.apply(EditorCommand::RemoveEntryOrKill, &history);
    assert_eq!(outcome, EditorOutcome::RemoveEntry("secreto 1".into()));
    history.remove("secreto 1");
    editor.entry_removed(&history);
    assert_eq!(editor.buffer().text(), "secreto 2");
    history.remove("secreto 2");
    editor.entry_removed(&history);
    assert_eq!(editor.buffer().text(), "sec");
}

#[test]
fn command_backspace_kills_the_line_when_not_browsing() {
    let (mut editor, history) = (LineEditor::default(), history(&["x"]));
    typed(&mut editor, "abc", &history);
    assert_eq!(editor.apply(EditorCommand::RemoveEntryOrKill, &history), EditorOutcome::Changed);
    assert!(editor.buffer().is_empty());
}

#[test]
fn shell_keys() {
    let (mut editor, history) = (LineEditor::default(), history(&[]));
    assert_eq!(
        editor.apply(EditorCommand::EndOfInput, &history),
        EditorOutcome::Shell(ShellKey::EndOfInput)
    );
    typed(&mut editor, "abc", &history);
    assert_eq!(
        editor.apply(EditorCommand::Cancel, &history),
        EditorOutcome::Shell(ShellKey::Interrupt)
    );
    assert!(editor.buffer().is_empty());
    assert_eq!(
        editor.apply(EditorCommand::ClearScreen, &history),
        EditorOutcome::Shell(ShellKey::ClearScreen)
    );
}

impl LineEditor {
    fn default_history() -> HistoryList {
        HistoryList::default()
    }
}
