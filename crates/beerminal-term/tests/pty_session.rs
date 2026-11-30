//! Integration tests against a real PTY.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use beerminal_core::ports::{CellSide, EventSink, SelectionKind, SessionEvent, TerminalSession};
use beerminal_core::screen::{CellFlags, CellPixels, GridPoint, GridSize, ScreenSnapshot};
use beerminal_core::theme::Palette;
use beerminal_term::{PtySession, SessionOptions, ShellCommand};

const SIZE: GridSize = GridSize { cols: 40, rows: 5 };
const CELL: CellPixels = CellPixels {
    width: 8.0,
    height: 16.0,
};
const TIMEOUT: Duration = Duration::from_secs(5);

fn options() -> SessionOptions {
    SessionOptions {
        scrollback_lines: 100,
        palette: Palette::default_dark(),
        integration: None,
    }
}

fn sh(script: &str) -> ShellCommand {
    ShellCommand {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), script.to_owned()],
        working_directory: None,
        env: Vec::new(),
    }
}

fn row_text(snapshot: &ScreenSnapshot, row: u16) -> String {
    snapshot
        .row(row)
        .iter()
        .map(|cell| cell.ch)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn output_reaches_the_snapshot_and_exit_is_reported() {
    let exited = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&exited);
    let sink: EventSink = Arc::new(move |event| {
        if event == SessionEvent::Exited {
            flag.store(true, Ordering::SeqCst);
        }
    });

    let session =
        PtySession::spawn(sh("printf 'hola beerminal'"), SIZE, CELL, options(), sink).unwrap();
    let mut snapshot = ScreenSnapshot::new(SIZE);
    let shown = wait_until(|| {
        session.snapshot(&mut snapshot);
        row_text(&snapshot, 0) == "hola beerminal"
    });

    assert!(shown, "first row was {:?}", row_text(&snapshot, 0));
    assert!(
        wait_until(|| exited.load(Ordering::SeqCst)),
        "exit was not reported"
    );
}

#[test]
fn input_is_delivered_to_the_program() {
    let sink: EventSink = Arc::new(|_| {});
    let session = PtySession::spawn(
        sh("read line; echo \"got:$line\""),
        SIZE,
        CELL,
        options(),
        sink,
    )
    .unwrap();
    session.write_input(b"cerveza\r".to_vec()).unwrap();

    let mut snapshot = ScreenSnapshot::new(SIZE);
    let shown = wait_until(|| {
        session.snapshot(&mut snapshot);
        (0..SIZE.rows).any(|row| row_text(&snapshot, row) == "got:cerveza")
    });
    assert!(shown);
}

#[test]
fn resize_changes_the_snapshot_size() {
    let sink: EventSink = Arc::new(|_| {});
    let session = PtySession::spawn(sh("sleep 5"), SIZE, CELL, options(), sink).unwrap();
    let bigger = GridSize { cols: 60, rows: 10 };
    session.resize(bigger, CELL).unwrap();

    let mut snapshot = ScreenSnapshot::new(SIZE);
    session.snapshot(&mut snapshot);
    assert_eq!(snapshot.size(), bigger);
}

#[test]
fn clipboard_escape_sequences_are_ignored() {
    // OSC 52 must not reach the clipboard nor break later output.
    let sink: EventSink = Arc::new(|_| {});
    let script = "printf '\\033]52;c;aG9sYQ==\\007ok'";
    let session = PtySession::spawn(sh(script), SIZE, CELL, options(), sink).unwrap();

    let mut snapshot = ScreenSnapshot::new(SIZE);
    let shown = wait_until(|| {
        session.snapshot(&mut snapshot);
        row_text(&snapshot, 0) == "ok"
    });
    assert!(shown);
}

#[test]
fn background_color_queries_are_answered() {
    // OSC 11 asks for the background color; the reply arrives as terminal input.
    let sink: EventSink = Arc::new(|_| {});
    let script = "stty raw -echo; printf '\\033]11;?\\007'; head -c 24 | od -c | head -2";
    let session = PtySession::spawn(sh(script), SIZE, CELL, options(), sink).unwrap();

    let mut snapshot = ScreenSnapshot::new(SIZE);
    let shown = wait_until(|| {
        session.snapshot(&mut snapshot);
        (0..SIZE.rows).any(|row| row_text(&snapshot, row).contains("1   6   1   6   /   1   8"))
    });
    assert!(
        shown,
        "rows: {:?}",
        (0..SIZE.rows)
            .map(|row| row_text(&snapshot, row))
            .collect::<Vec<_>>()
    );
}

#[test]
fn selection_is_marked_and_copied() {
    let sink: EventSink = Arc::new(|_| {});
    let session = PtySession::spawn(
        sh("printf 'uno dos tres'; sleep 5"),
        SIZE,
        CELL,
        options(),
        sink,
    )
    .unwrap();
    let mut snapshot = ScreenSnapshot::new(SIZE);
    assert!(wait_until(|| {
        session.snapshot(&mut snapshot);
        row_text(&snapshot, 0) == "uno dos tres"
    }));
    assert_eq!(session.selection_text(), None);

    // Double-click on "dos" selects the whole word.
    session.begin_selection(
        GridPoint { col: 5, row: 0 },
        CellSide::Left,
        SelectionKind::Word,
    );
    assert_eq!(session.selection_text().as_deref(), Some("dos"));

    // Dragging a character selection from "u" to the "d" of "dos".
    session.begin_selection(
        GridPoint { col: 0, row: 0 },
        CellSide::Left,
        SelectionKind::Cell,
    );
    session.extend_selection(GridPoint { col: 4, row: 0 }, CellSide::Right);
    assert_eq!(session.selection_text().as_deref(), Some("uno d"));

    session.snapshot(&mut snapshot);
    let selected: Vec<bool> = snapshot
        .row(0)
        .iter()
        .map(|cell| cell.flags.contains(CellFlags::SELECTED))
        .collect();
    assert_eq!(&selected[..6], [true, true, true, true, true, false]);

    session.clear_selection();
    assert_eq!(session.selection_text(), None);
}

#[test]
fn mouse_modes_are_reported() {
    use beerminal_core::screen::MouseTracking;
    let sink: EventSink = Arc::new(|_| {});
    let script = "printf '\\033[?1002h\\033[?1006h\\033[?1004h'; sleep 5";
    let session = PtySession::spawn(sh(script), SIZE, CELL, options(), sink).unwrap();
    let mut snapshot = ScreenSnapshot::new(SIZE);
    let reported = wait_until(|| {
        session.snapshot(&mut snapshot);
        snapshot.modes.mouse == MouseTracking::Drag
    });
    assert!(reported);
    assert!(snapshot.modes.sgr_mouse);
    assert!(snapshot.modes.focus_events);
}
