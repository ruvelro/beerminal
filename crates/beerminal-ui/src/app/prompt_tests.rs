//! End-to-end tests of the prompt: a real zsh, a real history database and
//! the same controller the window uses. Only the window itself is missing.

// Helper functions here are test code too, although they are not `#[test]`s.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use beerminal_core::history::{HistoryService, HostKey};
use beerminal_core::keys::{Key, KeyPress, Modifiers, NamedKey};
use beerminal_core::ports::{EventSink, HistoryStore, SessionEvent, TerminalSession};
use beerminal_core::screen::{CellPixels, Color, GridPoint, GridSize, ScreenSnapshot};
use beerminal_core::shell::ShellEvent;
use beerminal_core::theme::Palette;
use beerminal_infra::{LocalFileSystem, SqliteHistory};
use beerminal_term::{
    integration_files, IntegrationPaths, PtySession, SessionOptions, ShellCommand,
};

use super::prompt::{KeyResult, PromptController};

const SIZE: GridSize = GridSize { cols: 60, rows: 12 };
const TIMEOUT: Duration = Duration::from_secs(10);
const ZSH: &str = "/bin/zsh";
const PROMPT: &str = "listo> ";
const CONTROL: Modifiers = Modifiers { control: true, ..Modifiers::NONE };
const COMMAND: Modifiers = Modifiers { command: true, ..Modifiers::NONE };

/// A zsh in a private home directory, driven through the prompt controller.
struct Harness {
    home: PathBuf,
    session: PtySession,
    events: Receiver<ShellEvent>,
    prompt: PromptController,
}

impl Harness {
    fn new(label: &str, extra_zshrc: &str) -> Option<Self> {
        Self::prepared(label, extra_zshrc, |_| {})
    }

    /// Like [`Harness::new`], running `prepare` on the home directory before zsh starts.
    fn prepared(label: &str, extra_zshrc: &str, prepare: impl FnOnce(&Path)) -> Option<Self> {
        if !Path::new(ZSH).exists() {
            return None;
        }
        let home =
            std::env::temp_dir().join(format!("beerminal-prompt-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("integration")).unwrap();
        for (name, contents) in integration_files() {
            fs::write(home.join("integration").join(name), contents).unwrap();
        }
        fs::write(home.join(".zshrc"), format!("PS1='{PROMPT}'\n{extra_zshrc}\n")).unwrap();
        prepare(&home);

        let (sender, events) = channel();
        let sink: EventSink = Arc::new(move |event| {
            if let SessionEvent::Shell(event) = event {
                let _ = sender.send(*event);
            }
        });
        let command = ShellCommand {
            program: ZSH.to_owned(),
            args: vec!["-i".to_owned()],
            working_directory: Some(home.clone()),
            env: vec![
                ("HOME".to_owned(), home.to_string_lossy().into_owned()),
                // Used only by the test that connects to a stand-in server.
                (
                    "FAKE_REMOTE_HOME".to_owned(),
                    home.join("servidor").to_string_lossy().into_owned(),
                ),
                ("FAKE_REMOTE_SHELL".to_owned(), "/bin/bash".to_owned()),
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
        let store = SqliteHistory::open(&home.join("history.db"), 1000).unwrap();
        let history = HistoryService::new(Box::new(store), true);
        let prompt = PromptController::new(history, Arc::new(LocalFileSystem), Some(home.clone()));

        let mut harness = Self { home, session, events, prompt };
        harness.wait_for_prompt();
        Some(harness)
    }

    /// Feeds shell events to the controller until a prompt is ready.
    fn wait_for_prompt(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let event = self
                .events
                .recv_timeout(remaining)
                .unwrap_or_else(|_| panic!("no prompt; screen:\n{}", self.screen()));
            let ready = matches!(event, ShellEvent::PromptReady(_));
            if matches!(event, ShellEvent::RemoteRequested { .. }) {
                // The window would ask the user; these tests always accept.
                self.session.answer_remote(true).unwrap();
            }
            self.prompt.shell_event(event, true);
            if ready {
                return;
            }
        }
    }

    fn snapshot(&self, with_editor: bool) -> ScreenSnapshot {
        let mut snapshot = ScreenSnapshot::new(SIZE);
        self.session.snapshot(&mut snapshot);
        if with_editor {
            self.prompt.overlay(&mut snapshot);
        }
        snapshot
    }

    /// The screen as the window would show it, one line per row.
    fn screen(&self) -> String {
        rows_of(&self.snapshot(true)).join("\n")
    }

    /// The row the cursor is on, with or without the editor drawn.
    fn cursor_row(&self, with_editor: bool) -> String {
        let snapshot = self.snapshot(with_editor);
        let row = snapshot.cursor.expect("cursor visible").point.row;
        rows_of(&snapshot).swap_remove(usize::from(row))
    }

    fn press(&mut self, key: Key, modifiers: Modifiers, text: Option<&str>) -> KeyResult {
        let press = KeyPress { key, modifiers, text: text.map(str::to_owned) };
        let modes = self.snapshot(false).modes;
        let result = self.prompt.key(&press, &self.session, modes).unwrap();
        self.prompt.send_queries(&self.session).unwrap();
        assert!(self.prompt.take_problem().is_none(), "history storage failed");
        result
    }

    /// Lets queries to a remote shell and their answers go back and forth
    /// until nothing more happens, as the window does while it is idle.
    fn settle(&mut self) {
        loop {
            // Drawing is what notices which remote files are needed.
            let _ = self.snapshot(true);
            self.prompt.send_queries(&self.session).unwrap();
            let Ok(event) = self.events.recv_timeout(Duration::from_millis(400)) else { return };
            self.prompt.shell_event(event, true);
        }
    }

    fn named(&mut self, key: NamedKey, modifiers: Modifiers) -> KeyResult {
        self.press(Key::Named(key), modifiers, None)
    }

    fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            let result = self.press(Key::Char(ch), Modifiers::NONE, Some(&ch.to_string()));
            assert_eq!(result, KeyResult::Edited);
        }
    }

    /// Types `line`, presses Enter and waits for the next prompt.
    fn run(&mut self, line: &str) {
        self.type_text(line);
        self.enter();
    }

    fn enter(&mut self) {
        assert_eq!(self.named(NamedKey::Enter, Modifiers::NONE), KeyResult::SentToShell);
        self.wait_for_prompt();
    }

    /// The commands stored in the database, read through a second connection.
    fn stored_commands(&self) -> Vec<String> {
        let store = SqliteHistory::open(&self.home.join("history.db"), 1000).unwrap();
        let block = self.session.last_block();
        let context = block.map(|block| block.context).expect("a command has run");
        let host = HostKey::from_context(&context).unwrap();
        store.recent(&host, 100).unwrap().into_iter().map(|entry| entry.command).collect()
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

fn rows_of(snapshot: &ScreenSnapshot) -> Vec<String> {
    (0..snapshot.size().rows)
        .map(|row| snapshot.row(row).iter().map(|cell| cell.ch).collect::<String>())
        .map(|row| row.trim_end().to_owned())
        .collect()
}

/// The foreground color of the cell `offset` columns after the prompt.
fn color_after_prompt(harness: &Harness, offset: u16) -> Color {
    let snapshot = harness.snapshot(true);
    let row = snapshot.cursor.unwrap().point.row;
    let col = PROMPT.len() as u16 + offset;
    snapshot.cell(GridPoint { col, row }).unwrap().fg
}

#[test]
fn typing_is_edited_here_and_enter_runs_it_in_the_shell() {
    let Some(mut harness) = Harness::new("run", "") else {
        return;
    };
    harness.type_text("echo hola");
    assert_eq!(harness.cursor_row(true), "listo> echo hola");
    assert_eq!(harness.cursor_row(false), "listo>", "the shell has not received the text yet");

    harness.enter();
    let screen = harness.screen();
    assert!(screen.contains("listo> echo hola\nhola\nlisto>"), "{screen}");
    let block = harness.session.last_block().unwrap();
    assert_eq!((block.command.as_str(), block.exit_code), ("echo hola", Some(0)));
    assert_eq!(harness.prompt.line(), Some(""), "a fresh line at the new prompt");
}

#[test]
fn commands_are_highlighted_as_known_or_unknown() {
    let Some(mut harness) = Harness::new("highlight", "alias saluda='echo hola'") else {
        return;
    };
    harness.type_text("saluda --fuerte \"a b\"");
    assert_eq!(color_after_prompt(&harness, 0), Color::Indexed(2), "an alias is a command");
    assert_eq!(color_after_prompt(&harness, 7), Color::Indexed(6), "option");
    assert_eq!(color_after_prompt(&harness, 16), Color::Indexed(3), "string");
    harness.named(NamedKey::Backspace, COMMAND);

    harness.type_text("nocmdxyz .zshrc");
    assert_eq!(color_after_prompt(&harness, 0), Color::Indexed(1), "unknown command");
    let snapshot = harness.snapshot(true);
    let row = snapshot.cursor.unwrap().point.row;
    let path_cell = snapshot.cell(GridPoint { col: PROMPT.len() as u16 + 9, row }).unwrap();
    assert!(
        path_cell.flags.contains(beerminal_core::screen::CellFlags::UNDERLINE),
        "an existing file is underlined"
    );
}

#[test]
fn history_is_recalled_suggested_and_stored() {
    let Some(mut harness) = Harness::new("history", "") else {
        return;
    };
    harness.run("echo primero");
    harness.run("echo segundo");
    harness.run("(exit 3)");

    // Up walks back through the history and Down returns to the empty line.
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("(exit 3)"));
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo segundo"));
    harness.named(NamedKey::Down, Modifiers::NONE);
    harness.named(NamedKey::Down, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some(""));
    harness.type_text("echo p");

    // The rest of the most recent match is offered dimmed, and Right accepts it.
    assert_eq!(harness.cursor_row(true), "listo> echo primero");
    assert_eq!(color_after_prompt(&harness, 8), Color::Indexed(8), "the suggestion is dimmed");
    assert_eq!(harness.prompt.line(), Some("echo p"));
    harness.named(NamedKey::Right, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo primero"));
    harness.enter();

    assert_eq!(harness.stored_commands(), ["echo primero", "(exit 3)", "echo segundo"]);
}

#[test]
fn secrets_are_masked_and_space_prefixed_commands_are_not_stored() {
    let Some(mut harness) = Harness::new("secrets", "") else {
        return;
    };
    harness.run("export MI_TOKEN=abc123");
    harness.run(" echo oculto");
    harness.run("echo visible");
    assert_eq!(harness.stored_commands(), ["echo visible", "export MI_TOKEN=[REDACTED]"]);
    assert!(harness.screen().contains("oculto"), "the hidden command still ran");
}

#[test]
fn a_recalled_command_can_be_deleted_for_good() {
    let Some(mut harness) = Harness::new("delete", "") else {
        return;
    };
    harness.run("echo conservar");
    harness.run("echo borrar-esto");
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo borrar-esto"));
    harness.named(NamedKey::Backspace, COMMAND);
    assert_eq!(harness.prompt.line(), Some("echo conservar"), "the next entry takes its place");
    assert_eq!(harness.stored_commands(), ["echo conservar"]);
}

#[test]
fn history_search_finds_and_places_a_command() {
    let Some(mut harness) = Harness::new("search", "") else {
        return;
    };
    harness.run("echo manzana");
    harness.run("echo pera");
    harness.press(Key::Char('r'), CONTROL, None);
    harness.type_text("manz");
    let screen = harness.screen();
    assert!(screen.contains("Historial: manz"), "{screen}");
    assert!(screen.contains("echo manzana") && !screen.contains("✓      echo pera"), "{screen}");
    harness.named(NamedKey::Enter, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo manzana"), "placed on the line, not run");
    assert!(!harness.screen().contains("Historial:"));
}

#[test]
fn an_open_quote_continues_on_the_next_line() {
    let Some(mut harness) = Harness::new("multiline", "") else {
        return;
    };
    harness.type_text("echo \"uno");
    assert_eq!(harness.named(NamedKey::Enter, Modifiers::NONE), KeyResult::Edited);
    harness.type_text("dos\"");
    harness.enter();
    let block = harness.session.last_block().unwrap();
    assert_eq!(block.command, "echo \"uno\ndos\"");
    assert!(harness.screen().contains("\nuno\ndos\n"), "{}", harness.screen());
}

#[test]
fn control_c_discards_the_line_and_gives_a_new_prompt() {
    let Some(mut harness) = Harness::new("cancel", "") else {
        return;
    };
    harness.type_text("rm -rf algo");
    assert_eq!(harness.press(Key::Char('c'), CONTROL, None), KeyResult::Edited);
    harness.wait_for_prompt();
    assert_eq!(harness.prompt.line(), Some(""));
    assert!(harness.session.last_block().is_none(), "nothing was run");
}

#[test]
fn unknown_keys_hand_the_line_and_cursor_over_to_the_shell() {
    let Some(mut harness) = Harness::new("handover", "bindkey -e") else {
        return;
    };
    harness.type_text("echo abd");
    harness.named(NamedKey::Left, Modifiers::NONE);
    // Control+T is not an editor key: zsh receives the line, with its cursor
    // where ours was, and swaps the two characters around it.
    assert_eq!(harness.press(Key::Char('t'), CONTROL, None), KeyResult::SentToShell);
    assert_eq!(harness.prompt.line(), None, "the shell's own editor is in charge now");

    let received = wait_until(|| harness.cursor_row(false) == "listo> echo adb");
    assert!(received, "{}", harness.screen());
    harness.session.write_input(b"\r".to_vec()).unwrap();
    harness.wait_for_prompt();
    assert_eq!(harness.session.last_block().unwrap().command, "echo adb");
    assert_eq!(harness.prompt.line(), Some(""), "editing resumes at the next prompt");
}

#[test]
fn the_shells_own_history_is_imported_once() {
    let zshrc = "HISTFILE=$HOME/.zsh_history";
    let history = ": 1700000000:0;comando-antiguo --de zsh\n: 1700000001:0; oculto\n";
    let prepare = |home: &Path| fs::write(home.join(".zsh_history"), history).unwrap();
    let Some(mut harness) = Harness::prepared("import", zshrc, prepare) else {
        return;
    };
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("comando-antiguo --de zsh"));
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("comando-antiguo --de zsh"), "nothing older");
}

#[test]
fn tab_completes_commands_files_and_git_branches() {
    let prepare = |home: &Path| {
        fs::create_dir_all(home.join("proyecto/.git/refs/heads/feature")).unwrap();
        fs::write(home.join("proyecto/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(home.join("proyecto/.git/refs/heads/main"), "0\n").unwrap();
        fs::write(home.join("proyecto/.git/refs/heads/feature/login"), "0\n").unwrap();
        fs::write(home.join("proyecto/informe final.txt"), "x").unwrap();
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::write(home.join(".ssh/config"), "Host servidor-web\n  HostName 10.0.0.9\n").unwrap();
    };
    let Some(mut harness) = Harness::prepared("complete", "alias saluda-al-mundo=true", prepare)
    else {
        return;
    };
    let tab = |harness: &mut Harness| harness.named(NamedKey::Tab, Modifiers::NONE);

    // A unique command (an alias the shell reported) is completed with a space.
    harness.type_text("saluda-al");
    assert_eq!(tab(&mut harness), KeyResult::Edited);
    assert_eq!(harness.prompt.line(), Some("saluda-al-mundo "));
    harness.named(NamedKey::Backspace, COMMAND);

    // A directory, then a file with a space in its name, escaped for the shell.
    harness.type_text("cd pro");
    tab(&mut harness);
    assert_eq!(harness.prompt.line(), Some("cd proyecto/"));
    harness.enter();
    harness.type_text("cat inf");
    tab(&mut harness);
    assert_eq!(harness.prompt.line(), Some("cat informe\\ final.txt "));
    harness.enter();
    assert_eq!(
        harness.session.last_block().unwrap().exit_code,
        Some(0),
        "the shell found the file"
    );

    // Git branches come from the repository in the shell's directory.
    harness.type_text("git checkout fea");
    tab(&mut harness);
    assert_eq!(harness.prompt.line(), Some("git checkout feature/login "));
    harness.named(NamedKey::Backspace, COMMAND);

    // SSH hosts come from ~/.ssh/config.
    harness.type_text("ssh serv");
    tab(&mut harness);
    assert_eq!(harness.prompt.line(), Some("ssh servidor-web "));
}

#[test]
fn several_candidates_open_a_menu_to_choose_from() {
    let prepare = |home: &Path| {
        for name in ["notas-enero.txt", "notas-febrero.txt", "notas-marzo.txt"] {
            fs::write(home.join(name), "x").unwrap();
        }
    };
    let Some(mut harness) = Harness::prepared("menu", "", prepare) else {
        return;
    };
    harness.type_text("cat no");
    harness.named(NamedKey::Tab, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("cat notas-"), "the shared part is written");
    let screen = harness.screen();
    assert!(screen.contains("notas-febrero.txt") && screen.contains("3 candidatos"), "{screen}");

    // Tab walks the list, writing each candidate; Shift+Tab goes back.
    harness.named(NamedKey::Tab, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("cat notas-enero.txt"));
    harness.named(NamedKey::Tab, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("cat notas-febrero.txt"));
    let shift = Modifiers { shift: true, ..Modifiers::NONE };
    harness.named(NamedKey::Tab, shift);
    assert_eq!(harness.prompt.line(), Some("cat notas-enero.txt"));

    // Enter accepts without running; Escape on a new menu restores the line.
    assert_eq!(harness.named(NamedKey::Enter, Modifiers::NONE), KeyResult::Edited);
    assert_eq!(harness.prompt.line(), Some("cat notas-enero.txt "));
    assert!(!harness.screen().contains("candidatos"));
    harness.named(NamedKey::Backspace, COMMAND);
    harness.type_text("cat notas-m");
    harness.named(NamedKey::Backspace, Modifiers::NONE);
    harness.named(NamedKey::Tab, Modifiers::NONE);
    harness.named(NamedKey::Tab, Modifiers::NONE);
    harness.named(NamedKey::Escape, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("cat notas-"));

    // Typing while the menu is open closes it and keeps typing.
    harness.named(NamedKey::Tab, Modifiers::NONE);
    harness.type_text("m");
    assert_eq!(harness.prompt.line(), Some("cat notas-m"));
    assert!(!harness.screen().contains("candidatos"));
}

#[test]
fn with_nothing_to_offer_tab_goes_to_the_shell() {
    let Some(mut harness) = Harness::new("fallback", "") else {
        return;
    };
    harness.type_text("echo zzzz-no-existe");
    assert_eq!(harness.named(NamedKey::Tab, Modifiers::NONE), KeyResult::SentToShell);
    assert_eq!(harness.prompt.line(), None);
}

#[test]
fn each_server_has_its_own_history_and_local_files_are_not_offered_there() {
    const FAKE_SSH: &str = "#!/bin/sh\nfor last; do :; done\nHOME=$FAKE_REMOTE_HOME\n\
        SHELL=$FAKE_REMOTE_SHELL\nexport HOME SHELL\nunset ZDOTDIR\ncd \"$HOME\" || exit 1\n\
        exec \"$SHELL\" -c \"$last\"\n";
    let prepare = |home: &Path| {
        use std::os::unix::fs::PermissionsExt;
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::create_dir_all(home.join("servidor")).unwrap();
        fs::write(home.join("bin/ssh"), FAKE_SSH).unwrap();
        fs::set_permissions(home.join("bin/ssh"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(home.join("servidor/.bashrc"), "PS1='remoto> '\n").unwrap();
        let old = "echo cortado\n#1700000000\necho de-otro-dia\n";
        fs::write(home.join("servidor/.bash_history"), old).unwrap();
        fs::write(home.join("servidor/informe remoto.txt"), "x").unwrap();
        fs::create_dir_all(home.join("servidor/.git/refs/heads")).unwrap();
        fs::write(home.join("servidor/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(home.join("servidor/.git/refs/heads/produccion"), "0\n").unwrap();
        fs::write(home.join("archivo-local.txt"), "x").unwrap();
    };
    let zshrc = "PATH=\"$HOME/bin:$PATH\"";
    let Some(mut harness) = Harness::prepared("remote", zshrc, prepare) else { return };
    harness.run("echo solo-local");

    // Connect: the next prompt is the server's, with a history of its own
    // that starts with what the server's shell had saved.
    harness.run("ssh servidor");
    assert!(harness.screen().contains("remoto>"), "{}", harness.screen());
    harness.settle();
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo de-otro-dia"), "imported from the server");
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo de-otro-dia"), "nothing local, no timestamps");
    harness.named(NamedKey::Down, Modifiers::NONE);
    harness.named(NamedKey::Down, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some(""));
    harness.run("echo solo-remoto");
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo solo-remoto"));
    harness.named(NamedKey::Down, Modifiers::NONE);

    // Tab asks the server about its own files: the answer arrives a moment
    // later and completes the word. This machine's files are never offered.
    harness.type_text("cat inf");
    assert_eq!(harness.named(NamedKey::Tab, Modifiers::NONE), KeyResult::Edited);
    harness.settle();
    assert_eq!(harness.prompt.line(), Some("cat informe\\ remoto.txt "));
    harness.named(NamedKey::Backspace, COMMAND);

    // A file of this machine is not on the server: with nothing to offer,
    // Tab is left to the remote shell's own completion.
    harness.type_text("cat archivo-l");
    assert_eq!(harness.named(NamedKey::Tab, Modifiers::NONE), KeyResult::SentToShell);
    // Let the server finish answering what was asked while typing: an
    // interruption in the middle of an answer leaves stray text on its line.
    harness.settle();
    harness.session.write_input(vec![0x03]).unwrap();
    harness.wait_for_prompt();

    // Branches of the repository on the server, read through the same channel.
    harness.type_text("git checkout pro");
    harness.named(NamedKey::Tab, Modifiers::NONE);
    harness.settle();
    assert_eq!(harness.prompt.line(), Some("git checkout produccion "));
    harness.named(NamedKey::Backspace, COMMAND);

    // An existing remote path is recognised (underlined) once the server answers.
    harness.type_text("ls informe\\ remoto.txt");
    harness.settle();
    let snapshot = harness.snapshot(true);
    let row = snapshot.cursor.unwrap().point.row;
    let cell = snapshot.cell(GridPoint { col: "remoto> ls i".len() as u16, row }).unwrap();
    assert!(
        cell.flags.contains(beerminal_core::screen::CellFlags::UNDERLINE),
        "{}",
        harness.screen()
    );
    harness.named(NamedKey::Backspace, COMMAND);

    // A typo is fixed against the commands of the server's shell.
    harness.run("ehco remoto");
    assert_eq!(harness.session.last_block().unwrap().exit_code, Some(127));
    assert!(harness.cursor_row(true).starts_with("remoto> echo remoto"), "{}", harness.screen());
    harness.named(NamedKey::Right, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo remoto"));
    harness.named(NamedKey::Backspace, COMMAND);

    let remote = harness.session.last_block().unwrap().context;
    assert_eq!(remote.scope, beerminal_core::shell::ShellScope::Remote);
    assert_eq!(harness.stored_commands(), ["ehco remoto", "echo solo-remoto", "echo de-otro-dia"]);

    // Back home, the local history is intact and has nothing from the server.
    harness.run("exit");
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("ssh servidor"));
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo solo-local"));
    harness.named(NamedKey::Up, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo solo-local"), "nothing older");
}

fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn a_mistyped_command_is_offered_fixed_at_the_next_prompt() {
    let Some(mut harness) = Harness::new("typo", "") else {
        return;
    };
    harness.run("ehco hola");
    assert_eq!(harness.session.last_block().unwrap().exit_code, Some(127));
    assert_eq!(harness.cursor_row(true), "listo> echo hola", "offered as a suggestion");
    assert!(harness.screen().contains("¿Querías decir «echo hola»?"), "{}", harness.screen());
    assert_eq!(harness.prompt.line(), Some(""), "nothing is typed for the user");

    harness.named(NamedKey::Right, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("echo hola"));
    assert!(!harness.screen().contains("¿Querías decir"), "the question goes with the offer");
    harness.enter();
    assert!(harness.screen().contains("\nhola\n"), "{}", harness.screen());
    assert_eq!(harness.cursor_row(true), "listo>", "a command that worked needs no fix");

    harness.run("ehco adios");
    harness.type_text("x");
    harness.named(NamedKey::Backspace, Modifiers::NONE);
    assert_eq!(harness.cursor_row(true), "listo>", "typing anything dismisses the offer");
}

#[test]
fn after_making_a_directory_going_into_it_is_offered() {
    let Some(mut harness) = Harness::new("followup", "") else {
        return;
    };
    harness.run("mkdir 'mis fotos'");
    assert_eq!(harness.cursor_row(true), "listo> cd 'mis fotos'", "offered as a suggestion");
    assert!(!harness.screen().contains("¿Querías decir"), "it fixes nothing");
    assert_eq!(harness.prompt.line(), Some(""), "nothing is typed for the user");

    harness.named(NamedKey::Right, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("cd 'mis fotos'"));
    harness.enter();
    assert_eq!(harness.session.last_block().unwrap().exit_code, Some(0));
    assert_eq!(harness.cursor_row(true), "listo>", "offered once");

    harness.run("mkdir 'mis fotos'");
    harness.run("mkdir 'mis fotos'");
    assert_eq!(harness.cursor_row(true), "listo>", "it failed: there is nothing new to enter");
}

#[test]
fn the_likeliest_path_is_offered_while_typing_and_right_takes_it() {
    let prepare = |home: &Path| {
        fs::create_dir_all(home.join("proyectos/web")).unwrap();
        fs::write(home.join("proyectos/leeme.txt"), "x").unwrap();
    };
    let Some(mut harness) = Harness::prepared("inline", "", prepare) else { return };
    harness.type_text("cd pro");
    assert_eq!(harness.cursor_row(true), "listo> cd proyectos/", "offered dimmed");
    assert_eq!(harness.prompt.line(), Some("cd pro"));
    harness.named(NamedKey::Right, Modifiers::NONE);
    assert_eq!(harness.prompt.line(), Some("cd proyectos/"), "one directory per press");
    assert_eq!(harness.cursor_row(true), "listo> cd proyectos/", "nothing typed of the next one");
    harness.type_text("w");
    assert_eq!(harness.cursor_row(true), "listo> cd proyectos/web/");
    harness.named(NamedKey::Right, Modifiers::NONE);
    harness.enter();
    assert_eq!(harness.session.last_block().unwrap().exit_code, Some(0));

    // A command typed before still comes first, whole.
    harness.run("cd ../..");
    harness.type_text("cd p");
    assert_eq!(harness.cursor_row(true), "listo> cd proyectos/web/", "from the history");
}

/// The local file system, counting how many directories it lists.
struct CountingFiles(std::sync::atomic::AtomicUsize);

impl beerminal_core::ports::FileSystem for CountingFiles {
    fn exists(&self, path: &Path) -> bool {
        LocalFileSystem.exists(path)
    }

    fn read(&self, path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
        LocalFileSystem.read(path, max_bytes)
    }

    fn list_dir(&self, path: &Path, limit: usize) -> Option<Vec<beerminal_core::ports::DirEntry>> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        LocalFileSystem.list_dir(path, limit)
    }
}

#[test]
fn drawing_the_same_line_again_does_not_list_directories_again() {
    let prepare = |home: &Path| fs::create_dir_all(home.join("proyectos")).unwrap();
    let Some(mut harness) = Harness::prepared("inline-cache", "", prepare) else { return };
    let files = Arc::new(CountingFiles(std::sync::atomic::AtomicUsize::new(0)));
    harness.prompt.files = files.clone();
    let listed = || files.0.load(std::sync::atomic::Ordering::Relaxed);

    harness.type_text("cd pro");
    assert_eq!(harness.cursor_row(true), "listo> cd proyectos/");
    let after_first_frame = listed();
    assert!(after_first_frame > 0);
    for _ in 0..10 {
        assert_eq!(harness.cursor_row(true), "listo> cd proyectos/");
    }
    assert_eq!(listed(), after_first_frame, "one look per text, not per frame");

    harness.type_text("y");
    harness.cursor_row(true);
    assert!(listed() > after_first_frame, "a new text is looked up again");
}
