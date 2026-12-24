//! End-to-end tests of the bash integration against the system's bash.

// Helper functions here are test code too, although they are not `#[test]`s.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use beerminal_core::block::Block;
use beerminal_core::ports::{EventSink, SessionEvent, TerminalSession};
use beerminal_core::remote::{encode_request, Query};
use beerminal_core::screen::{CellPixels, GridSize, ScreenSnapshot};
use beerminal_core::shell::ShellEvent;
use beerminal_core::theme::Palette;
use beerminal_term::{
    integration_files, IntegrationPaths, PtySession, SessionOptions, ShellCommand,
};

const SIZE: GridSize = GridSize { cols: 100, rows: 12 };
const TIMEOUT: Duration = Duration::from_secs(10);
const BASH: &str = "/bin/bash";

struct Sandbox {
    home: PathBuf,
    session: PtySession,
    events: Arc<Mutex<Vec<ShellEvent>>>,
}

impl Sandbox {
    fn new(label: &str, bashrc: &str) -> Option<Self> {
        if !Path::new(BASH).exists() {
            return None;
        }
        let home =
            std::env::temp_dir().join(format!("beerminal-bash-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("integration")).unwrap();
        for (name, contents) in integration_files() {
            fs::write(home.join("integration").join(name), contents).unwrap();
        }
        fs::write(home.join(".bashrc"), format!("PS1='listo> '\n{bashrc}\n")).unwrap();

        let events = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&events);
        let sink: EventSink = Arc::new(move |event| {
            if let SessionEvent::Shell(event) = event {
                collected.lock().unwrap().push(*event);
            }
        });
        let command = ShellCommand {
            program: BASH.to_owned(),
            args: vec!["-l".to_owned()],
            working_directory: Some(home.clone()),
            env: vec![
                ("HOME".to_owned(), home.to_string_lossy().into_owned()),
                // The locale most people have, and the one in which bash 3.2
                // is slowest with long strings: start-up must stay quick in it.
                ("LC_ALL".to_owned(), "en_US.UTF-8".to_owned()),
            ],
        };
        let options = SessionOptions {
            scrollback_lines: 500,
            block_spacing: beerminal_term::BlockSpacing::NONE,
            palette: Palette::default_dark(),
            integration: Some(IntegrationPaths {
                directory: home.join("integration"),
                user_zdotdir: None,
            }),
        };
        let cell = CellPixels { width: 8.0, height: 16.0 };
        let session = PtySession::spawn(command, SIZE, cell, options, sink).unwrap();
        let sandbox = Self { home, session, events };
        assert!(sandbox.wait_for_prompts(1), "no prompt; screen:\n{}", sandbox.screen());
        Some(sandbox)
    }

    fn prompts(&self) -> usize {
        let events = self.events.lock().unwrap();
        events.iter().filter(|event| matches!(event, ShellEvent::PromptReady(_))).count()
    }

    fn wait_for_prompts(&self, count: usize) -> bool {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            if self.prompts() >= count {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// Runs `line` and returns its finished block.
    fn run(&self, line: &str) -> Block {
        let before = self.prompts();
        self.session.write_input(format!("{line}\r").into_bytes()).unwrap();
        assert!(self.wait_for_prompts(before + 1), "no new prompt; screen:\n{}", self.screen());
        self.session.last_block().unwrap_or_else(|| panic!("no block; screen:\n{}", self.screen()))
    }

    fn screen(&self) -> String {
        let mut snapshot = ScreenSnapshot::new(SIZE);
        self.session.snapshot(&mut snapshot);
        (0..SIZE.rows)
            .map(|row| snapshot.row(row).iter().map(|cell| cell.ch).collect::<String>())
            .map(|row| row.trim_end().to_owned())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn commands_become_blocks_with_their_exit_codes() {
    let Some(sandbox) = Sandbox::new("blocks", "") else {
        return;
    };
    let ok = sandbox.run("echo hola");
    assert_eq!((ok.command.as_str(), ok.exit_code), ("echo hola", Some(0)));
    assert_eq!(ok.context.shell.as_deref(), Some("bash"));
    assert!(ok.context.cwd.is_some() && ok.context.host.is_some());

    let failed = sandbox.run("(exit 7)");
    assert_eq!(failed.exit_code, Some(7));

    // The whole line is reported, not just its first simple command.
    let pipeline = sandbox.run("echo 'a;b' 100% | cat && true");
    assert_eq!(pipeline.command, "echo 'a;b' 100% | cat && true");
    assert_eq!(pipeline.exit_code, Some(0));
}

#[test]
fn an_empty_line_gives_a_prompt_but_no_block() {
    let Some(sandbox) = Sandbox::new("empty", "") else {
        return;
    };
    sandbox.run("true");
    let before = sandbox.prompts();
    sandbox.session.write_input(b"\r".to_vec()).unwrap();
    assert!(sandbox.wait_for_prompts(before + 1));
    assert_eq!(sandbox.session.last_block().unwrap().command, "true");
}

#[test]
fn the_users_dotfiles_and_prompt_command_still_work() {
    let bashrc = "export FROM_BASHRC=si\nPROMPT_COMMAND='MI_CONTADOR=$((MI_CONTADOR+1));'\nalias saluda='echo hola'";
    let Some(sandbox) = Sandbox::new("dotfiles", bashrc) else {
        return;
    };
    let block = sandbox.run("echo \"rc=$FROM_BASHRC n=$MI_CONTADOR\"");
    assert_eq!(block.exit_code, Some(0));
    let screen = sandbox.screen();
    assert!(screen.contains("rc=si n=1"), "{screen}");

    // `$?` of the previous command still reaches the next one.
    sandbox.run("(exit 4)");
    sandbox.run("echo \"anterior=$?\"");
    assert!(sandbox.screen().contains("anterior=4"), "{}", sandbox.screen());

    let events = sandbox.events.lock().unwrap();
    let (commands, variables) = events
        .iter()
        .find_map(|event| match event {
            ShellEvent::NamesChanged { commands, variables } => Some((commands, variables)),
            _ => None,
        })
        .expect("names reported");
    for expected in ["saluda", "cd", "ls", "if"] {
        assert!(commands.iter().any(|name| name == expected), "missing command {expected}");
    }
    assert!(variables.iter().any(|name| name == "FROM_BASHRC"));
    assert!(commands.iter().all(|name| !name.starts_with('_')));
}

#[test]
fn the_nonce_is_not_inherited_and_forged_marks_are_ignored() {
    let Some(sandbox) = Sandbox::new("nonce", "") else {
        return;
    };
    sandbox.run("echo \"nonce=${BEERMINAL_NONCE:-none} env=$(env | grep -c BEERMINAL)\"");
    assert!(sandbox.screen().contains("nonce=none env=0"), "{}", sandbox.screen());

    let zeros = "0".repeat(32);
    let forged = format!("printf '\\033]7717;{zeros};command-start;cmd=FORGED\\007'; (exit 3)");
    let block = sandbox.run(&forged);
    assert!(block.command.starts_with("printf"), "{}", block.command);
    assert_eq!(block.exit_code, Some(3));
}

#[test]
fn an_exported_prompt_takes_no_nonce_to_the_programs_run() {
    let Some(sandbox) = Sandbox::new("exported", "export PS1") else {
        return;
    };
    let block = sandbox.run("echo \"leaked=$(env | grep -c 'prompt-end')\"; (exit 4)");
    assert!(sandbox.screen().contains("leaked=0"), "{}", sandbox.screen());
    // And the prompt is still told apart: the block ended where it should.
    assert_eq!(block.exit_code, Some(4));
    assert_eq!(sandbox.run("true").exit_code, Some(0));
}

#[test]
fn commands_kept_out_of_bashs_history_are_marked_as_such() {
    let Some(sandbox) = Sandbox::new("ignorespace", "HISTCONTROL=ignorespace") else {
        return;
    };
    sandbox.run("echo visible");
    let hidden = sandbox.run(" echo oculto");
    assert!(hidden.command.starts_with(' '), "{:?}", hidden.command);
    assert!(hidden.command.contains("echo oculto"));
}

#[test]
fn the_prompt_is_complete_when_it_is_reported() {
    let Some(sandbox) = Sandbox::new("promptend", "") else {
        return;
    };
    let mut snapshot = ScreenSnapshot::new(SIZE);
    sandbox.session.snapshot(&mut snapshot);
    let cursor = snapshot.cursor.expect("cursor visible").point;
    let line: String = snapshot.row(cursor.row).iter().map(|cell| cell.ch).collect();
    assert_eq!(line.trim_end(), "listo>");
    assert_eq!(cursor.col, 7);
}

#[test]
fn file_queries_are_answered_without_touching_the_line() {
    let Some(sandbox) = Sandbox::new("query", "") else { return };
    fs::create_dir_all(sandbox.home.join("datos/carpeta")).unwrap();
    fs::write(sandbox.home.join("datos/mi archivo.txt"), "uno\n\tdos;tres\n").unwrap();
    fs::write(sandbox.home.join("datos/.oculto"), "x").unwrap();
    let answer = |id: u64, query: Query| {
        sandbox.session.write_input(encode_request(id, &query)).unwrap();
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            let found = sandbox.events.lock().unwrap().iter().find_map(|event| match event {
                ShellEvent::QueryAnswered { id: answered, data } if *answered == id => {
                    Some(data.clone())
                }
                _ => None,
            });
            if let Some(data) = found {
                return data;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("no answer to {id}; screen:\n{}", sandbox.screen());
    };

    let listing = answer(1, Query::List(sandbox.home.join("datos"))).expect("the directory exists");
    let mut entries: Vec<&str> = listing.lines().collect();
    entries.sort_unstable();
    assert_eq!(entries, [".oculto", "carpeta/", "mi archivo.txt"]);

    let contents = answer(2, Query::Read(sandbox.home.join("datos/mi archivo.txt")));
    assert_eq!(contents.as_deref(), Some("uno\n\tdos;tres"));
    assert_eq!(answer(3, Query::List(sandbox.home.join("no-existe"))), None);

    // The queries did not run anything, and the shell still works.
    assert!(sandbox.session.last_block().is_none());
    let prompts_before = sandbox.prompts();
    assert_eq!(sandbox.run("echo sigue-vivo").exit_code, Some(0));
    assert!(sandbox.prompts() > prompts_before);
}
