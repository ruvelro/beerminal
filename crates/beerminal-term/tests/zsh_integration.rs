//! End-to-end tests of the zsh integration against a real zsh.

// Helper functions here are test code too, although they are not `#[test]`s.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use beerminal_core::block::{Block, BlockStatus};
use beerminal_core::ports::{EventSink, SessionEvent, TerminalSession};
use beerminal_core::remote::{encode_request, Query};
use beerminal_core::screen::{CellPixels, GridSize, ScreenSnapshot};
use beerminal_core::shell::ShellEvent;
use beerminal_core::theme::Palette;
use beerminal_term::{
    integration_files, IntegrationPaths, PtySession, SessionOptions, ShellCommand,
};

const SIZE: GridSize = GridSize { cols: 100, rows: 12 };
const CELL: CellPixels = CellPixels { width: 8.0, height: 16.0 };
const TIMEOUT: Duration = Duration::from_secs(10);
const ZSH: &str = "/bin/zsh";

/// A scratch home directory with the integration installed, removed on drop.
struct Sandbox(PathBuf);

impl Sandbox {
    fn new(label: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("beerminal-zsh-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("integration")).unwrap();
        for (name, contents) in integration_files() {
            fs::write(dir.join("integration").join(name), contents).unwrap();
        }
        // A short prompt: the default one names the machine, and a long name
        // wraps the command line, which moves every row the tests count.
        fs::write(dir.join(".zshrc"), "PS1='listo> '\n").unwrap();
        Self(dir)
    }

    fn home(&self) -> &Path {
        &self.0
    }

    fn session(&self, scrollback_lines: usize) -> PtySession {
        let command = ShellCommand {
            program: ZSH.to_owned(),
            args: vec!["-i".to_owned()],
            working_directory: Some(self.0.clone()),
            // A private HOME keeps the developer's own zsh configuration out of the test.
            env: vec![("HOME".to_owned(), self.0.to_string_lossy().into_owned())],
        };
        let options = SessionOptions {
            scrollback_lines,
            block_spacing: beerminal_term::BlockSpacing::NONE,
            palette: Palette::default_dark(),
            integration: Some(IntegrationPaths {
                directory: self.0.join("integration"),
                user_zdotdir: None,
            }),
        };
        let sink: EventSink = Arc::new(|_| {});
        PtySession::spawn(command, SIZE, CELL, options, sink).unwrap()
    }

    /// Like [`Sandbox::session`], but also collects the shell events.
    fn session_with_events(&self) -> (PtySession, Arc<Mutex<Vec<ShellEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&events);
        let sink: EventSink = Arc::new(move |event| {
            if let SessionEvent::Shell(event) = event {
                collected.lock().unwrap().push(*event);
            }
        });
        let command = ShellCommand {
            program: ZSH.to_owned(),
            args: vec!["-i".to_owned()],
            working_directory: Some(self.0.clone()),
            env: vec![("HOME".to_owned(), self.0.to_string_lossy().into_owned())],
        };
        let options = SessionOptions {
            scrollback_lines: 1000,
            block_spacing: beerminal_term::BlockSpacing::NONE,
            palette: Palette::default_dark(),
            integration: Some(IntegrationPaths {
                directory: self.0.join("integration"),
                user_zdotdir: None,
            }),
        };
        (PtySession::spawn(command, SIZE, CELL, options, sink).unwrap(), events)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait_for<T>(mut probe: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        if let Some(value) = probe() {
            return Some(value);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// Runs `line` and waits for the block it produces to finish.
fn run(session: &PtySession, line: &str) -> Block {
    let previous = session.last_block().map(|block| block.id);
    session.write_input(format!("{line}\r").into_bytes()).unwrap();
    wait_for(|| {
        session.last_block().filter(|block| Some(block.id) != previous && block.exit_code.is_some())
    })
    .unwrap_or_else(|| panic!("no finished block for {line:?}; screen:\n{}", screen(session)))
}

fn screen(session: &PtySession) -> String {
    let mut snapshot = ScreenSnapshot::new(SIZE);
    session.snapshot(&mut snapshot);
    (0..SIZE.rows)
        .map(|row| snapshot.row(row).iter().map(|cell| cell.ch).collect::<String>())
        .map(|row| row.trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

fn zsh_available() -> bool {
    Path::new(ZSH).exists()
}

#[test]
fn commands_become_blocks_with_their_exit_codes() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("blocks");
    let session = sandbox.session(1000);

    let ok = run(&session, "echo hola");
    assert_eq!(ok.command, "echo hola");
    assert_eq!(ok.status(), BlockStatus::Succeeded);
    assert_eq!(ok.context.shell.as_deref(), Some("zsh"));
    let cwd = ok.context.cwd.expect("cwd reported");
    assert!(cwd.ends_with(sandbox.home().file_name().unwrap().to_str().unwrap()), "{cwd}");

    let failed = run(&session, "(exit 7)");
    assert_eq!(failed.exit_code, Some(7));
    assert_eq!(failed.status(), BlockStatus::Failed);
    assert!(failed.duration.is_some());

    let odd = run(&session, "echo 'a;b' 100% && true");
    assert_eq!(odd.command, "echo 'a;b' 100% && true");
}

#[test]
fn blocks_are_located_on_screen() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("spans");
    let session = sandbox.session(1000);
    run(&session, "printf 'uno\\ndos\\ntres\\n'");
    run(&session, "(exit 1)");

    let mut snapshot = ScreenSnapshot::new(SIZE);
    session.snapshot(&mut snapshot);
    let spans = &snapshot.block_spans;
    assert_eq!(spans.len(), 2, "{spans:?}\n{}", screen(&session));
    assert_eq!(spans[0].status, BlockStatus::Succeeded);
    assert_eq!(spans[1].status, BlockStatus::Failed);
    // First block: its prompt line plus three lines of output.
    assert_eq!(spans[0].last_row - spans[0].first_row, 3, "{spans:?}\n{}", screen(&session));
    assert!(spans[1].first_row > spans[0].last_row);

    let text = screen(&session);
    let first_line = text.lines().nth(usize::from(spans[0].first_row)).unwrap();
    assert!(first_line.contains("printf"), "{first_line}");
}

#[test]
fn positions_survive_scrolling_past_a_full_history() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("scroll");
    // A tiny history fills up immediately, exercising the saturated case.
    let session = sandbox.session(30);
    run(&session, "seq 1 200");
    run(&session, "echo marcador");

    let mut snapshot = ScreenSnapshot::new(SIZE);
    session.snapshot(&mut snapshot);
    let span = snapshot.block_spans.last().copied().expect("a visible block");
    let text = screen(&session);
    let first_line = text.lines().nth(usize::from(span.first_row)).unwrap();
    assert!(first_line.contains("echo marcador"), "{span:?}\n{text}");
}

#[test]
fn forged_marks_are_ignored_and_the_nonce_is_not_inherited() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("forged");
    let session = sandbox.session(1000);

    // Output that imitates marks, with a made-up nonce, must change nothing.
    let zeros = "0".repeat(32);
    let forged = format!(
        "printf '\\033]7717;{zeros};command-start;cmd=FORGED\\007\\033]7717;{zeros};command-end;status=0\\007'; (exit 3)"
    );
    let block = run(&session, &forged);
    assert!(block.command.starts_with("printf"), "{}", block.command);
    assert_eq!(block.exit_code, Some(3));

    // Programs started from the shell do not receive the nonce.
    run(&session, "echo \"nonce=${BEERMINAL_NONCE:-none} env=$(env | grep -c BEERMINAL)\"");
    assert!(screen(&session).contains("nonce=none env=0"), "{}", screen(&session));

    // The integration did not leave ZDOTDIR pointing at our directory.
    run(&session, "echo \"zdotdir=${ZDOTDIR:-unset}\"");
    assert!(screen(&session).contains("zdotdir=unset"), "{}", screen(&session));
}

#[test]
fn the_users_own_zshenv_and_zshrc_still_load() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("dotfiles");
    fs::write(sandbox.home().join(".zshenv"), "export FROM_ZSHENV=si\n").unwrap();
    fs::write(sandbox.home().join(".zshrc"), "FROM_ZSHRC=si\nprecmd() { :; }\n").unwrap();
    let session = sandbox.session(1000);

    let block = run(&session, "echo \"env=$FROM_ZSHENV rc=$FROM_ZSHRC\"");
    assert_eq!(block.exit_code, Some(0));
    assert!(screen(&session).contains("env=si rc=si"), "{}", screen(&session));
}

#[test]
fn the_shell_reports_prompts_names_and_the_command_cycle() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("events");
    fs::write(
        sandbox.home().join(".zshrc"),
        "alias saluda='echo hola'\nmifuncion() { :; }\nMI_VARIABLE=1\n",
    )
    .unwrap();
    let (session, events) = sandbox.session_with_events();
    run(&session, "saluda");

    // The next prompt must be reported once it is fully drawn.
    let prompts = wait_for(|| {
        let count = events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| matches!(event, ShellEvent::PromptReady(_)))
            .count();
        (count >= 2).then_some(count)
    });
    assert!(prompts.is_some(), "events: {:?}", events.lock().unwrap());

    let events = events.lock().unwrap();
    let names = events
        .iter()
        .find_map(|event| match event {
            ShellEvent::NamesChanged { commands, variables } => Some((commands, variables)),
            _ => None,
        })
        .expect("names reported");
    let (names, variables) = names;
    for expected in ["HOME", "PATH", "MI_VARIABLE"] {
        assert!(variables.iter().any(|name| name == expected), "missing variable {expected}");
    }
    assert!(variables.iter().all(|name| !name.starts_with('_')), "internal variables leaked");
    for expected in ["saluda", "mifuncion", "cd", "ls", "if"] {
        assert!(names.iter().any(|name| name == expected), "missing {expected}");
    }
    assert!(names.iter().all(|name| !name.starts_with('_')), "completion helpers leaked");

    let kinds: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            ShellEvent::PromptReady(_) => Some("prompt"),
            ShellEvent::CommandStarted(_) => Some("start"),
            ShellEvent::CommandFinished(_) => Some("end"),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, ["prompt", "start", "end", "prompt"]);
}

#[test]
fn the_prompt_is_complete_when_it_is_reported() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("promptend");
    fs::write(sandbox.home().join(".zshrc"), "PS1='listo> '\n").unwrap();
    let (session, events) = sandbox.session_with_events();
    let ready = wait_for(|| {
        events.lock().unwrap().iter().any(|e| matches!(e, ShellEvent::PromptReady(_))).then_some(())
    });
    assert!(ready.is_some());

    let mut snapshot = ScreenSnapshot::new(SIZE);
    session.snapshot(&mut snapshot);
    let cursor = snapshot.cursor.expect("cursor visible").point;
    let line: String = snapshot.row(cursor.row).iter().map(|cell| cell.ch).collect();
    assert_eq!(line.trim_end(), "listo>");
    assert_eq!(cursor.col, 7, "the cursor sits right after the prompt");
}

#[test]
fn file_queries_are_answered_without_touching_the_line() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("query");
    fs::create_dir_all(sandbox.home().join("datos/carpeta")).unwrap();
    fs::write(sandbox.home().join("datos/mi archivo.txt"), "uno\n\tdos;tres\n").unwrap();
    fs::write(sandbox.home().join("datos/.oculto"), "x").unwrap();
    let (session, events) = sandbox.session_with_events();
    let answer = |id: u64, query: Query| {
        session.write_input(encode_request(id, &query)).unwrap();
        wait_for(|| {
            events.lock().unwrap().iter().find_map(|event| match event {
                ShellEvent::QueryAnswered { id: answered, data } if *answered == id => {
                    Some(data.clone())
                }
                _ => None,
            })
        })
        .unwrap_or_else(|| panic!("no answer to {id}; screen:\n{}", screen(&session)))
    };
    wait_for(|| {
        events.lock().unwrap().iter().any(|e| matches!(e, ShellEvent::PromptReady(_))).then_some(())
    })
    .expect("a prompt");
    let before = screen(&session);

    let listing =
        answer(1, Query::List(sandbox.home().join("datos"))).expect("the directory exists");
    let mut entries: Vec<&str> = listing.lines().collect();
    entries.sort_unstable();
    assert_eq!(entries, [".oculto", "carpeta/", "mi archivo.txt"]);

    let contents = answer(2, Query::Read(sandbox.home().join("datos/mi archivo.txt")));
    assert_eq!(contents.as_deref(), Some("uno\n\tdos;tres"));
    assert_eq!(answer(3, Query::List(sandbox.home().join("no-existe"))), None);
    assert_eq!(
        answer(4, Query::Read(sandbox.home().join("datos"))),
        None,
        "a directory is not a file"
    );

    // Nothing was typed, shown or run because of the queries.
    assert_eq!(screen(&session), before);
    assert!(session.last_block().is_none());
    assert_eq!(run(&session, "echo sigue-vivo").exit_code, Some(0));
}

#[test]
fn the_output_of_a_block_can_be_read_back() {
    if !zsh_available() {
        return;
    }
    let sandbox = Sandbox::new("output");
    let session = sandbox.session(1000);
    run(&session, "echo antes");
    let block = run(&session, "printf 'uno\\ndos\\n'; ls /no-existe-xyz");
    assert_ne!(block.exit_code, Some(0));
    let output = session.block_output(block.id).expect("the block has a position");
    assert!(output.starts_with("uno\ndos\n"), "{output:?}");
    assert!(output.contains("No such file or directory"), "{output:?}");
    assert!(!output.contains("antes") && !output.contains("printf"), "only this command's output");
    assert_eq!(session.block_output(block.id + 999), None);
}
