//! Tests of the diagnosis assistant with real files and a real patch writer.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use beerminal_core::block::Block;
use beerminal_core::diagnosis::Diagnosis;
use beerminal_core::keys::{Key, KeyPress, Modifiers, NamedKey};
use beerminal_core::ports::{AiError, AiProvider, AiRequest};
use beerminal_core::shell::{ShellContext, ShellScope};
use beerminal_infra::{BackedUpWriter, LocalFileSystem};

use super::assist::{AssistAction, Assistant};

/// Stands in for a provider; the assistant only needs its name.
struct NamedProvider;

impl AiProvider for NamedProvider {
    fn label(&self) -> String {
        "Prueba (modelo)".to_owned()
    }

    fn diagnose(&self, _request: &AiRequest) -> Result<Diagnosis, AiError> {
        Err(AiError::Network("not used in these tests".to_owned()))
    }
}

/// A project directory with one file, and an assistant working in it.
struct Fixture {
    root: PathBuf,
    assistant: Assistant,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("beerminal-assist-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("proyecto")).unwrap();
        fs::write(root.join("proyecto/main.py"), "print('hola'\n").unwrap();
        fs::write(root.join("fuera.txt"), "secreto\n").unwrap();
        let writer = Arc::new(BackedUpWriter::new(root.join("copias")));
        Self { root, assistant: Assistant::new(Some(Arc::new(NamedProvider)), writer) }
    }

    fn block(&self, command: &str, exit_code: i32, scope: ShellScope) -> Block {
        // The real location: temporary directories are behind a symbolic link on macOS.
        let cwd = fs::canonicalize(self.root.join("proyecto")).unwrap();
        Block {
            id: 1,
            command: command.to_owned(),
            context: ShellContext {
                scope,
                cwd: Some(cwd.to_string_lossy().into_owned()),
                shell: Some("zsh".to_owned()),
                ..ShellContext::default()
            },
            extent: None,
            exit_code: Some(exit_code),
            started_at: Duration::ZERO,
            duration: None,
        }
    }

    /// Fails `command` and goes through consent up to the question being asked.
    fn ask(&mut self, command: &str, output: &str) -> (AiRequest, u64) {
        let block = self.block(command, 1, ShellScope::Local);
        self.assistant.command_finished(&block, Some(output.to_owned()));
        assert_eq!(self.assistant.start(&LocalFileSystem, false), AssistAction::None);
        match self.press_with_command(NamedKey::Enter) {
            AssistAction::Ask { request, generation, consented: true } => (request, generation),
            other => panic!("expected the question to be asked, got {other:?}"),
        }
    }

    fn press(&mut self, key: NamedKey) -> AssistAction {
        let press = KeyPress { key: Key::Named(key), modifiers: Modifiers::NONE, text: None };
        self.assistant.key(&press)
    }

    fn press_with_command(&mut self, key: NamedKey) -> AssistAction {
        let modifiers = Modifiers { command: true, ..Modifiers::NONE };
        let press = KeyPress { key: Key::Named(key), modifiers, text: None };
        self.assistant.key(&press)
    }

    fn answer(
        &mut self,
        generation: u64,
        action: &str,
        command: &str,
        path: &str,
        find: &str,
        replace: &str,
    ) {
        let diagnosis = Diagnosis::from_reply(
            "Falta cerrar el paréntesis.",
            action,
            command,
            path,
            find,
            replace,
        );
        let handled = self.assistant.answered(generation, Ok(diagnosis.unwrap()), &LocalFileSystem);
        assert_eq!(handled, AssistAction::None);
    }

    fn panel(&self) -> String {
        let lines = self.assistant.lines(80).unwrap_or_default();
        lines.into_iter().map(|line| line.text).collect::<Vec<_>>().join("\n")
    }

    fn file(&self) -> String {
        fs::read_to_string(self.root.join("proyecto/main.py")).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_failure_is_offered_previewed_and_explained() {
    let mut fixture = Fixture::new("flow");
    let block = fixture.block("python main.py", 1, ShellScope::Local);
    fixture
        .assistant
        .command_finished(&block, Some("SyntaxError: '(' was never closed\n".to_owned()));
    assert!(
        fixture.panel().contains("código 1") && fixture.panel().contains("⌘I"),
        "{}",
        fixture.panel()
    );

    // The first time, what will be sent is shown and nothing leaves yet.
    assert_eq!(fixture.assistant.start(&LocalFileSystem, false), AssistAction::None);
    let preview = fixture.panel();
    assert!(preview.contains("Se enviará a Prueba (modelo)"), "{preview}");
    assert!(preview.contains("python main.py") && preview.contains("SyntaxError"), "{preview}");

    // A plain Enter, perhaps typed ahead, sends nothing anywhere.
    assert_eq!(fixture.press(NamedKey::Enter), AssistAction::None);
    assert_eq!(fixture.panel(), preview);
    let AssistAction::Ask { request, generation, consented } =
        fixture.press_with_command(NamedKey::Enter)
    else {
        panic!("the question should be asked");
    };
    assert!(consented, "the agreement is to be remembered");
    assert!(request.message.contains("<exit_code>\n1\n</exit_code>"));
    assert!(fixture.panel().contains("Consultando"));

    // The explanation shows while it is being written.
    assert!(fixture.assistant.progressed(generation, "Falta cerrar".to_owned()));
    assert!(!fixture.assistant.progressed(generation, "Falta cerrar".to_owned()), "nothing new");
    assert!(!fixture.assistant.progressed(generation + 1, "otra".to_owned()), "another question");
    let writing = fixture.panel();
    assert!(writing.contains("Consultando") && writing.contains("Falta cerrar"), "{writing}");

    fixture.answer(generation, "command", "python3 main.py", "", "", "");
    let shown = fixture.panel();
    assert!(
        shown.contains("Falta cerrar el paréntesis.") && shown.contains("$ python3 main.py"),
        "{shown}"
    );
    assert_eq!(
        fixture.press(NamedKey::Enter),
        AssistAction::UseCommand("python3 main.py".to_owned())
    );
    assert_eq!(fixture.assistant.lines(80), None, "the panel closes");
}

#[test]
fn with_standing_consent_the_question_is_asked_at_once() {
    let mut fixture = Fixture::new("consent");
    let block = fixture.block("make", 2, ShellScope::Local);
    fixture.assistant.command_finished(&block, None);
    let action = fixture.assistant.start(&LocalFileSystem, true);
    assert!(matches!(action, AssistAction::Ask { consented: false, .. }), "{action:?}");
}

#[test]
fn declining_the_preview_sends_nothing() {
    let mut fixture = Fixture::new("decline");
    let block = fixture.block("make", 2, ShellScope::Local);
    fixture.assistant.command_finished(&block, None);
    fixture.assistant.start(&LocalFileSystem, false);
    assert_eq!(fixture.press(NamedKey::Escape), AssistAction::None);
    assert_eq!(fixture.assistant.lines(80), None);
}

#[test]
fn expected_failures_successes_and_a_disabled_feature_offer_nothing() {
    let mut fixture = Fixture::new("quiet");
    for (command, code) in [("grep x y", 1), ("ls", 0), ("sleep 9", 130)] {
        let block = fixture.block(command, code, ShellScope::Local);
        fixture.assistant.command_finished(&block, None);
        assert_eq!(fixture.assistant.lines(80), None, "{command}");
    }
    let action = fixture.assistant.start(&LocalFileSystem, true);
    assert!(matches!(action, AssistAction::Notify(_)), "nothing to diagnose");

    fixture.assistant.set_provider(None);
    let block = fixture.block("make", 2, ShellScope::Local);
    fixture.assistant.command_finished(&block, None);
    assert_eq!(fixture.assistant.lines(80), None);
}

#[test]
fn a_file_change_is_shown_applied_and_can_be_undone() {
    let mut fixture = Fixture::new("patch");
    let (_request, generation) = fixture.ask("python main.py", "SyntaxError");
    fixture.answer(generation, "patch", "", "main.py", "print('hola'\n", "print('hola')\n");
    let shown = fixture.panel();
    assert!(shown.contains("- print('hola'") && shown.contains("+ print('hola')"), "{shown}");
    assert_eq!(fixture.file(), "print('hola'\n", "nothing is written before accepting");

    // A plain Enter, perhaps typed before the answer appeared, changes nothing.
    assert_eq!(fixture.press(NamedKey::Enter), AssistAction::None);
    assert_eq!(fixture.file(), "print('hola'\n");
    assert!(fixture.panel().contains("⌘Intro"), "the answer stays on screen");

    let applied = fixture.press_with_command(NamedKey::Enter);
    assert!(
        matches!(&applied, AssistAction::Notify(text) if text.contains("main.py")),
        "{applied:?}"
    );
    assert_eq!(fixture.file(), "print('hola')\n");
    assert_eq!(fs::read_dir(fixture.root.join("copias")).unwrap().count(), 1, "a backup was kept");

    assert!(matches!(fixture.assistant.undo(), AssistAction::Notify(_)));
    assert_eq!(fixture.file(), "print('hola'\n");
    let again = fixture.assistant.undo();
    assert!(matches!(&again, AssistAction::Notify(text) if text.contains("No hay")), "{again:?}");
}

#[test]
fn a_change_outside_the_project_cannot_be_applied() {
    let mut fixture = Fixture::new("outside");
    let (_request, generation) = fixture.ask("cat x", "error");
    fixture.answer(generation, "patch", "", "../fuera.txt", "secreto", "cambiado");
    assert!(fixture.panel().contains("No se puede aplicar"), "{}", fixture.panel());
    assert_eq!(fixture.press(NamedKey::Enter), AssistAction::None);
    assert_eq!(fs::read_to_string(fixture.root.join("fuera.txt")).unwrap(), "secreto\n");
}

#[test]
fn a_change_to_a_file_that_runs_by_itself_carries_a_warning() {
    let mut fixture = Fixture::new("sensitive");
    fs::write(fixture.root.join("proyecto/.envrc"), "export A=1\n").unwrap();
    let (_request, generation) = fixture.ask("direnv allow", "error");
    fixture.answer(generation, "patch", "", ".envrc", "A=1", "A=2");
    assert!(fixture.panel().contains("⚠"), "{}", fixture.panel());

    let (_request, generation) = fixture.ask("python main.py", "SyntaxError");
    fixture.answer(generation, "patch", "", "main.py", "print('hola'", "print('hola')");
    assert!(!fixture.panel().contains("⚠"), "{}", fixture.panel());
}

#[test]
fn a_file_edited_meanwhile_is_not_overwritten() {
    let mut fixture = Fixture::new("stale");
    let (_request, generation) = fixture.ask("python main.py", "SyntaxError");
    fixture.answer(generation, "patch", "", "main.py", "print('hola'\n", "print('hola')\n");
    fs::write(fixture.root.join("proyecto/main.py"), "# ya lo arreglé\nprint('hola')\n").unwrap();
    let outcome = fixture.press_with_command(NamedKey::Enter);
    assert!(
        matches!(&outcome, AssistAction::Notify(text) if text.contains("No se pudo")),
        "{outcome:?}"
    );
    assert_eq!(fixture.file(), "# ya lo arreglé\nprint('hola')\n");
}

#[test]
fn on_a_server_file_changes_are_only_described() {
    let mut fixture = Fixture::new("remote");
    let block = fixture.block("python main.py", 1, ShellScope::Remote);
    fixture.assistant.command_finished(&block, None);
    let AssistAction::Ask { generation, .. } = fixture.assistant.start(&LocalFileSystem, true)
    else {
        panic!("the question should be asked");
    };
    fixture.answer(generation, "patch", "", "main.py", "print('hola'\n", "print('hola')\n");
    assert!(fixture.panel().contains("En un servidor"), "{}", fixture.panel());
    assert_eq!(fixture.press(NamedKey::Enter), AssistAction::None);
    assert_eq!(fixture.file(), "print('hola'\n", "the local file with the same name is untouched");
}

#[test]
fn dangerous_commands_carry_a_warning_and_are_never_run() {
    let mut fixture = Fixture::new("danger");
    let (_request, generation) = fixture.ask("rm build", "rm: build: is a directory");
    fixture.answer(generation, "command", "rm -rf build", "", "", "");
    assert!(fixture.panel().contains("⚠"), "{}", fixture.panel());
    // Accepting only places it on the line; running it is the user's Enter.
    assert_eq!(fixture.press(NamedKey::Enter), AssistAction::UseCommand("rm -rf build".to_owned()));
}

#[test]
fn a_cancelled_or_superseded_question_ignores_its_answer() {
    let mut fixture = Fixture::new("cancel");
    let (_request, generation) = fixture.ask("make", "error");
    assert_eq!(fixture.press(NamedKey::Escape), AssistAction::None);
    let diagnosis = Diagnosis::from_reply("tarde", "command", "ls", "", "", "").unwrap();
    assert_eq!(
        fixture.assistant.answered(generation, Ok(diagnosis), &LocalFileSystem),
        AssistAction::Ignored
    );
    assert_eq!(fixture.assistant.lines(80), None);

    let (_request, generation) = fixture.ask("make", "error");
    fixture.assistant.command_started();
    let late = fixture.assistant.answered(
        generation,
        Err(AiError::Network("x".to_owned())),
        &LocalFileSystem,
    );
    assert_eq!(late, AssistAction::Ignored);
}

#[test]
fn provider_errors_become_a_notice() {
    let mut fixture = Fixture::new("error");
    let (_request, generation) = fixture.ask("make", "error");
    let failure = Err(AiError::NotConfigured("no hay clave".to_owned()));
    let action = fixture.assistant.answered(generation, failure, &LocalFileSystem);
    assert!(
        matches!(&action, AssistAction::Notify(text) if text.contains("no hay clave")),
        "{action:?}"
    );
}

#[test]
fn everything_that_would_be_sent_can_be_read_by_scrolling() {
    let mut fixture = Fixture::new("scroll");
    let output: String = (1..=60).map(|line| format!("salida {line}\n")).collect();
    let block = fixture.block("make", 2, ShellScope::Local);
    fixture.assistant.command_finished(&block, Some(output));
    assert_eq!(fixture.assistant.start(&LocalFileSystem, false), AssistAction::None);

    let top = fixture.panel();
    assert!(top.contains("<command>") && !top.contains("salida 60"), "{top}");
    assert!(top.contains("líneas 1–12 de"), "{top}");

    let mut seen = top;
    for _ in 0..20 {
        assert_eq!(fixture.press(NamedKey::PageDown), AssistAction::None);
        seen.push_str(&fixture.panel());
    }
    for line in 1..=60 {
        assert!(seen.contains(&format!("salida {line}\n")), "line {line} was never shown");
    }
    assert!(fixture.panel().contains("</output>"), "{}", fixture.panel());

    // Scrolling past the end does not have to be undone line by line.
    let bottom = fixture.panel();
    assert_eq!(fixture.press(NamedKey::Up), AssistAction::None);
    assert_ne!(fixture.panel(), bottom);
    assert!(matches!(
        fixture.press_with_command(NamedKey::Enter),
        AssistAction::Ask { consented: true, .. }
    ));
}

#[test]
fn the_panel_leaves_the_window_shortcuts_alone() {
    let mut fixture = Fixture::new("shortcuts");
    let (_request, generation) = fixture.ask("make", "error");
    let command_t = KeyPress {
        key: Key::Char('t'),
        modifiers: Modifiers { command: true, ..Modifiers::NONE },
        text: None,
    };
    assert_eq!(fixture.assistant.key(&command_t), AssistAction::Ignored);
    let letter = KeyPress { key: Key::Char('l'), modifiers: Modifiers::NONE, text: None };
    assert_eq!(fixture.assistant.key(&letter), AssistAction::None);

    fixture.answer(generation, "command", "make clean", "", "", "");
    assert_eq!(fixture.assistant.key(&command_t), AssistAction::Ignored);
    assert_eq!(fixture.press(NamedKey::Enter), AssistAction::UseCommand("make clean".to_owned()));
}

#[test]
fn help_is_wanted_only_for_failures_worth_explaining() {
    let fixture = Fixture::new("wanted");
    let wanted = |command, code| {
        fixture.assistant.would_offer(&fixture.block(command, code, ShellScope::Local))
    };
    assert!(wanted("make", 2));
    assert!(!wanted("make", 0));
    assert!(!wanted("grep x notas.txt", 1), "no match is not an error");
    assert!(!wanted("sleep 100", 130), "an interruption is not an error");
}
