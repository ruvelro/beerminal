//! Tests of `emulator`.

use super::view::visible_point;
use super::*;
use beerminal_core::ports::FindDirection;
use beerminal_core::ports::{EventSink, SessionEvent};
use beerminal_core::screen::{GridPoint, ScreenSnapshot};
use beerminal_core::shell::{ShellEvent, ShellScope};
use beerminal_core::theme::Palette;
use std::sync::{Arc, Mutex};

#[test]
fn text_is_found_in_both_directions_and_selected() {
    let (mut emulator, _events) = emulator();
    emulator.process(b"uno error: a.b\r\ndos\r\ntres Error: axb\r\ncuatro\r\n");
    assert!(emulator.find("error", FindDirection::Older), "ignores case without capitals");
    assert_eq!(emulator.term.selection_to_string().as_deref(), Some("Error"));
    assert!(emulator.find("error", FindDirection::Older));
    assert_eq!(emulator.term.selection_to_string().as_deref(), Some("error"));
    assert!(emulator.find("error", FindDirection::Newer));
    assert_eq!(emulator.term.selection_to_string().as_deref(), Some("Error"));

    emulator.term.selection = None;
    assert!(emulator.find("a.b", FindDirection::Older), "the dot is not a wildcard");
    assert_eq!(emulator.term.selection_to_string().as_deref(), Some("a.b"));
    assert!(emulator.find("a.b", FindDirection::Older), "wraps around to the only match");
    assert!(!emulator.find("no está", FindDirection::Older));
    assert!(!emulator.find("", FindDirection::Older));
    assert!(!emulator.find("Uno", FindDirection::Older), "capitals make it exact");
}

#[test]
fn matches_in_the_scrollback_are_brought_into_view() {
    let (mut emulator, _events) = emulator();
    emulator.process(b"aguja\r\n");
    for _ in 0..30 {
        emulator.process(b"paja\r\n");
    }
    assert!(emulator.find("aguja", FindDirection::Older));
    let mut snapshot = ScreenSnapshot::new(GridSize::new(40, 5));
    emulator.snapshot(&mut snapshot);
    let visible: String = snapshot.row(0).iter().map(|cell| cell.ch).collect();
    assert!(visible.starts_with("aguja"), "{visible:?}");
}

#[test]
fn scrollback_lines_shift_into_view() {
    assert_eq!(visible_point(-3, 4, 3), Some(GridPoint { col: 4, row: 0 }));
    assert_eq!(visible_point(0, 0, 0), Some(GridPoint { col: 0, row: 0 }));
}

/// An emulator with local nonce `1111...` whose shell events are collected.
fn emulator() -> (Emulator, Arc<Mutex<Vec<ShellEvent>>>) {
    emulator_with(BlockSpacing::NONE)
}

const ONE_ROW: BlockSpacing = BlockSpacing { before_output: 1, after_output: 1 };

fn emulator_with(block_spacing: BlockSpacing) -> (Emulator, Arc<Mutex<Vec<ShellEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let collected = Arc::clone(&events);
    let sink: EventSink = Arc::new(move |event| {
        if let SessionEvent::Shell(event) = event {
            collected.lock().unwrap().push(*event);
        }
    });
    let (input, _queue) = std::sync::mpsc::channel();
    let listener = SessionListener::new(sink, Palette::default_dark(), input);
    let nonce = SessionNonce::from_random([0x11; 16]);
    (Emulator::new(GridSize::new(40, 8), 100, block_spacing, Some(nonce), listener), events)
}

fn mark(nonce: &SessionNonce, event: &str) -> Vec<u8> {
    format!("\x1b]7717;{};{event}\x07", nonce.as_str()).into_bytes()
}

#[test]
fn a_remote_shell_is_trusted_only_while_its_connection_lasts() {
    let (mut emulator, events) = emulator();
    let local = SessionNonce::from_random([0x11; 16]);
    let remote = SessionNonce::from_random([0x22; 16]);
    let kinds = || -> Vec<String> {
        events.lock().unwrap().drain(..).map(|event| format!("{event:?}")).collect()
    };

    // Before any request, the remote secret means nothing.
    emulator.process(&mark(&remote, "prompt-end"));
    assert!(!emulator.accept_remote(remote.clone()), "nothing was requested");
    assert!(kinds().is_empty());

    emulator.process(&mark(&local, "command-start;cmd=ssh web"));
    emulator.process(&mark(&local, "remote-request;dest=web"));
    assert!(emulator.accept_remote(remote.clone()));
    kinds();

    // Now its marks count, and its context is stamped as remote.
    emulator.process(&mark(&remote, "context;cwd=/srv;user=root;host=web1"));
    emulator.process(&mark(&remote, "prompt-end"));
    let ready = events.lock().unwrap().pop().unwrap();
    let ShellEvent::PromptReady(context) = ready else { panic!("{ready:?}") };
    assert_eq!(context.scope, ShellScope::Remote);
    assert_eq!(context.destination.as_deref(), Some("web"));
    assert_eq!(context.host.as_deref(), Some("web1"));

    // A remote command does not end the local one, and ids do not clash.
    emulator.process(&mark(&remote, "command-start;cmd=uptime"));
    emulator.process(&mark(&remote, "command-end;status=0"));
    assert!(emulator.blocks.is_running(), "the local ssh command is still running");
    let remote_block = emulator.last_block().unwrap();
    assert_eq!(remote_block.command, "uptime");
    assert!(remote_block.id >= REMOTE_ID_SPACING);
    assert_eq!(remote_block.context.scope, ShellScope::Remote);

    // A remote shell cannot request further integrations.
    emulator.process(&mark(&remote, "remote-request;dest=evil"));
    assert!(!emulator.accept_remote(SessionNonce::from_random([0x33; 16])));

    // When the local command ends, the remote secret is forgotten.
    emulator.process(&mark(&local, "command-end;status=0"));
    kinds();
    emulator.process(&mark(&remote, "command-start;cmd=forged"));
    assert!(kinds().is_empty());
}

#[test]
fn a_declined_or_unanswered_request_trusts_nothing() {
    let (mut emulator, events) = emulator();
    let local = SessionNonce::from_random([0x11; 16]);
    emulator.process(&mark(&local, "command-start;cmd=ssh web"));
    emulator.process(&mark(&local, "remote-request;dest=web"));
    assert!(emulator.reject_remote());
    assert!(!emulator.reject_remote(), "already answered");
    events.lock().unwrap().clear();
    emulator.process(&mark(&SessionNonce::from_random([0x22; 16]), "prompt-end"));
    assert!(events.lock().unwrap().is_empty());
}

#[test]
fn an_answer_that_comes_too_late_is_not_given() {
    let (mut emulator, _events) = emulator();
    let local = SessionNonce::from_random([0x11; 16]);
    emulator.process(&mark(&local, "command-start;cmd=ssh web"));
    emulator.process(&mark(&local, "remote-request;dest=web"));
    // The shell has given up waiting and ssh is already talking to the server.
    let Some(long_ago) = Instant::now().checked_sub(REMOTE_ANSWER_WINDOW) else { return };
    emulator.pending_remote = Some(("web".to_owned(), long_ago));
    assert!(!emulator.accept_remote(SessionNonce::from_random([0x22; 16])));
    assert!(!emulator.reject_remote(), "nor is a refusal typed");
    assert!(emulator.remotes.is_empty());
}

#[test]
fn lines_above_the_view_are_dropped() {
    assert_eq!(visible_point(-4, 0, 3), None);
}

/// The rows of the screen, without trailing spaces or trailing empty rows.
fn screen_of(emulator: &Emulator) -> Vec<String> {
    let mut snapshot = ScreenSnapshot::new(GridSize::new(40, 8));
    emulator.snapshot(&mut snapshot);
    let mut rows: Vec<String> = (0..8)
        .map(|row| snapshot.row(row).iter().map(|cell| cell.ch).collect::<String>())
        .map(|row| row.trim_end().to_owned())
        .collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    rows
}

#[test]
fn the_output_of_a_command_is_set_apart_by_empty_rows() {
    let (mut emulator, _events) = emulator_with(ONE_ROW);
    let local = SessionNonce::from_random([0x11; 16]);
    emulator.process(b"> ls\r\n");
    emulator.process(&mark(&local, "command-start;cmd=ls"));
    emulator.process(b"a.txt\r\nb.txt\r\n");
    emulator.process(&mark(&local, "command-end;status=0"));
    emulator.process(b"> ");
    assert_eq!(screen_of(&emulator), ["> ls", "", "a.txt", "b.txt", "", ">"]);
    let block = emulator.last_block().unwrap();
    assert_eq!(
        emulator.block_output(block.id).as_deref(),
        Some("a.txt\nb.txt\n"),
        "only its output"
    );
}

#[test]
fn the_rows_above_and_below_the_output_are_chosen_separately() {
    let spacing = BlockSpacing { before_output: 0, after_output: 2 };
    let (mut emulator, _events) = emulator_with(spacing);
    let local = SessionNonce::from_random([0x11; 16]);
    emulator.process(b"> ls\r\n");
    emulator.process(&mark(&local, "command-start;cmd=ls"));
    emulator.process(b"a.txt\r\n");
    emulator.process(&mark(&local, "command-end;status=0"));
    emulator.process(b"> ");
    assert_eq!(screen_of(&emulator), ["> ls", "a.txt", "", "", ">"]);
}

#[test]
fn a_command_that_prints_nothing_gets_a_single_empty_row() {
    let (mut emulator, _events) = emulator_with(ONE_ROW);
    let local = SessionNonce::from_random([0x11; 16]);
    emulator.process(b"> cd fotos\r\n");
    emulator.process(&mark(&local, "command-start;cmd=cd fotos"));
    emulator.process(&mark(&local, "command-end;status=0"));
    emulator.process(b"> ");
    assert_eq!(screen_of(&emulator), ["> cd fotos", "", ">"]);
}

#[test]
fn an_unfinished_last_line_is_left_for_the_shell_to_end() {
    let (mut emulator, _events) = emulator_with(ONE_ROW);
    let local = SessionNonce::from_random([0x11; 16]);
    emulator.process(b"> printf x\r\n");
    emulator.process(&mark(&local, "command-start;cmd=printf x"));
    emulator.process(b"x");
    emulator.process(&mark(&local, "command-end;status=0"));
    emulator.process(b"%\r\n> ");
    assert_eq!(screen_of(&emulator), ["> printf x", "", "x%", ">"]);
}

#[test]
fn rows_are_as_the_shell_left_them_when_spacing_is_off() {
    let (mut emulator, _events) = emulator();
    let local = SessionNonce::from_random([0x11; 16]);
    emulator.process(b"> ls\r\n");
    emulator.process(&mark(&local, "command-start;cmd=ls"));
    emulator.process(b"a.txt\r\n");
    emulator.process(&mark(&local, "command-end;status=0"));
    emulator.process(b"> ");
    assert_eq!(screen_of(&emulator), ["> ls", "a.txt", ">"]);
}

#[test]
fn wrapped_lines_and_wide_characters_are_read_as_they_were_written() {
    let (mut emulator, _events) = emulator();
    let local = SessionNonce::from_random([0x11; 16]);
    emulator.process(b"> x\r\n");
    emulator.process(&mark(&local, "command-start;cmd=x"));
    let long = "error: /una/ruta/bastante/larga/que/no/cabe/en/cuarenta/columnas.rs";
    emulator.process(format!("{long}\r\n日本語 ok\r\n").as_bytes());
    emulator.process(&mark(&local, "command-end;status=1"));
    emulator.process(b"> ");
    let block = emulator.last_block().unwrap();
    assert_eq!(emulator.block_output(block.id), Some(format!("{long}\n日本語 ok\n")));
}
