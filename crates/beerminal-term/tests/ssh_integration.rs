//! End-to-end tests of remote shell integration.
//!
//! There is no SSH server here, so a stand-in `ssh` earlier in the PATH
//! "connects" by running the remote command with another home directory and
//! shell. Everything else is real: the wrapper, the request to the terminal,
//! the bootstrap that travels in the command and the remote shell.

// Helper functions here are test code too, although they are not `#[test]`s.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use beerminal_core::block::Block;
use beerminal_core::ports::{EventSink, SessionEvent, TerminalSession};
use beerminal_core::screen::{CellPixels, GridSize, ScreenSnapshot};
use beerminal_core::shell::{ShellContext, ShellEvent, ShellScope};
use beerminal_core::theme::Palette;
use beerminal_term::{
    integration_files, IntegrationPaths, PtySession, SessionOptions, ShellCommand,
};

const SIZE: GridSize = GridSize { cols: 100, rows: 14 };
const TIMEOUT: Duration = Duration::from_secs(10);

const FAKE_SSH: &str = r#"#!/bin/sh
# Stands in for ssh in tests: the "server" is another home directory here.
last=
count=0
for arg in "$@"; do
    case $arg in
        -t) ;;
        *) last=$arg; count=$((count + 1)) ;;
    esac
done
HOME=$FAKE_REMOTE_HOME
SHELL=$FAKE_REMOTE_SHELL
export HOME SHELL
unset ZDOTDIR
cd "$HOME" || exit 1
if [ "$count" -le 1 ]; then
    exec "$SHELL" -i
fi
exec "$SHELL" -c "$last"
"#;

struct Sandbox {
    root: PathBuf,
    session: PtySession,
    events: Arc<Mutex<Vec<ShellEvent>>>,
}

impl Sandbox {
    fn new(label: &str, local_shell: &str, remote_shell: &str) -> Option<Self> {
        if !Path::new(local_shell).exists() || !Path::new(remote_shell).exists() {
            return None;
        }
        let root =
            std::env::temp_dir().join(format!("beerminal-ssh-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (home, remote_home) = (root.join("local"), root.join("remote"));
        for dir in
            [home.join("integration"), home.join("bin"), remote_home.clone(), root.join("tmp")]
        {
            fs::create_dir_all(dir).unwrap();
        }
        for (name, contents) in integration_files() {
            fs::write(home.join("integration").join(name), contents).unwrap();
        }
        let fake = home.join("bin").join("ssh");
        fs::write(&fake, FAKE_SSH).unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        for dotfile in [".zshrc", ".bashrc"] {
            // Login files may rebuild PATH; make sure the stand-in ssh stays first.
            fs::write(home.join(dotfile), "PS1='local> '\nPATH=\"$HOME/bin:$PATH\"\n").unwrap();
            fs::write(remote_home.join(dotfile), "PS1='remoto> '\nREMOTE_RC=cargado\n").unwrap();
        }

        let events = Arc::new(Mutex::new(Vec::new()));
        let collected = Arc::clone(&events);
        let sink: EventSink = Arc::new(move |event| {
            if let SessionEvent::Shell(event) = event {
                collected.lock().unwrap().push(*event);
            }
        });
        let path = format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", home.join("bin").display());
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let command = ShellCommand {
            program: local_shell.to_owned(),
            args: vec!["-i".to_owned()],
            working_directory: Some(home.clone()),
            env: vec![
                ("HOME".to_owned(), text(&home)),
                ("PATH".to_owned(), path),
                ("TMPDIR".to_owned(), text(&root.join("tmp"))),
                ("FAKE_REMOTE_HOME".to_owned(), text(&remote_home)),
                ("FAKE_REMOTE_SHELL".to_owned(), remote_shell.to_owned()),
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
        let sandbox = Self { root, session, events };
        sandbox.prompt(ShellScope::Local);
        Some(sandbox)
    }

    fn type_line(&self, line: &str) {
        self.session.write_input(format!("{line}\r").into_bytes()).unwrap();
    }

    /// Waits for an event accepted by `wanted`, consuming everything up to it.
    fn wait_for<T>(&self, what: &str, mut wanted: impl FnMut(&ShellEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            let mut events = self.events.lock().unwrap();
            if let Some(index) = events.iter().position(|event| wanted(event).is_some()) {
                let found = wanted(&events[index]);
                events.drain(..=index);
                return found.unwrap();
            }
            drop(events);
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out waiting for {what}; screen:\n{}", self.screen());
    }

    fn prompt(&self, scope: ShellScope) -> ShellContext {
        self.wait_for("a prompt", |event| match event {
            ShellEvent::PromptReady(context) if context.scope == scope => Some(context.clone()),
            _ => None,
        })
    }

    fn finished(&self) -> Block {
        self.wait_for("a finished command", |event| match event {
            ShellEvent::CommandFinished(block) => Some(block.clone()),
            _ => None,
        })
    }

    /// Runs `ssh servidor` and answers the terminal's question.
    fn connect(&self, integrate: bool) {
        self.type_line("ssh servidor");
        let destination = self.wait_for("the request to integrate", |event| match event {
            ShellEvent::RemoteRequested { destination } => Some(destination.clone()),
            _ => None,
        });
        assert_eq!(destination, "servidor");
        self.session.answer_remote(integrate).unwrap();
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

    fn wait_for_screen(&self, text: &str) {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            if self.screen().contains(text) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{text:?} never appeared; screen:\n{}", self.screen());
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The full round trip for a given pair of shells.
fn remote_shell_is_integrated(label: &str, local_shell: &str, remote_shell: &str) {
    let Some(sandbox) = Sandbox::new(label, local_shell, remote_shell) else { return };
    sandbox.connect(true);

    // The remote shell reports its own prompt, marked as remote by the terminal.
    let remote = sandbox.prompt(ShellScope::Remote);
    assert_eq!(remote.destination.as_deref(), Some("servidor"));
    assert_eq!(remote.shell.as_deref(), Path::new(remote_shell).file_name().unwrap().to_str());
    assert!(remote.cwd.unwrap().ends_with("/remote"), "it runs in the remote home");
    assert!(sandbox.screen().contains("remoto>"), "{}", sandbox.screen());

    // Its dotfiles loaded, and its commands are blocks of the remote shell.
    sandbox.type_line("echo \"rc=$REMOTE_RC\"; (exit 5)");
    let block = sandbox.finished();
    assert_eq!(block.exit_code, Some(5));
    assert_eq!(block.context.scope, ShellScope::Remote);
    assert!(sandbox.screen().contains("rc=cargado"), "{}", sandbox.screen());

    // The secret is not handed to programs, and nothing was left on the "server".
    sandbox.prompt(ShellScope::Remote);
    sandbox.type_line(
        "echo \"env=$(env | grep -c BEERMINAL) tmp=$(ls \"$TMPDIR\" | wc -l | tr -d ' ')\"",
    );
    sandbox.finished();
    assert!(sandbox.screen().contains("env=0 tmp=0"), "{}", sandbox.screen());

    // Leaving returns to the local shell; the connection was one local command.
    sandbox.prompt(ShellScope::Remote);
    sandbox.type_line("exit");
    let local = sandbox.finished();
    assert_eq!(local.command, "ssh servidor");
    assert_eq!(local.context.scope, ShellScope::Local);
    sandbox.prompt(ShellScope::Local);
}

#[test]
fn zsh_to_bash() {
    remote_shell_is_integrated("zsh-bash", "/bin/zsh", "/bin/bash");
}

#[test]
fn zsh_to_zsh() {
    remote_shell_is_integrated("zsh-zsh", "/bin/zsh", "/bin/zsh");
}

#[test]
fn bash_to_bash() {
    remote_shell_is_integrated("bash-bash", "/bin/bash", "/bin/bash");
}

#[test]
fn bash_to_zsh() {
    remote_shell_is_integrated("bash-zsh", "/bin/bash", "/bin/zsh");
}

#[test]
fn a_declined_connection_is_a_plain_ssh() {
    let Some(sandbox) = Sandbox::new("declined", "/bin/zsh", "/bin/bash") else { return };
    sandbox.connect(false);
    sandbox.wait_for_screen("remoto>");
    sandbox.type_line("echo \"nonce=${BEERMINAL_NONCE:-none}\"");
    sandbox.wait_for_screen("nonce=none");
    sandbox.type_line("exit");
    assert_eq!(sandbox.finished().command, "ssh servidor");
    let local = sandbox.prompt(ShellScope::Local);
    assert_eq!(local.scope, ShellScope::Local);
}

#[test]
fn an_unsupported_remote_shell_starts_normally() {
    // `sh` has no integration: the bootstrap must still give a working shell.
    let Some(sandbox) = Sandbox::new("plain-sh", "/bin/zsh", "/bin/sh") else { return };
    sandbox.connect(true);
    sandbox.type_line("echo \"vivo=$((6 * 7)) nonce=${BEERMINAL_NONCE:-none}\"");
    sandbox.wait_for_screen("vivo=42 nonce=none");
    sandbox.type_line("exit");
    assert_eq!(sandbox.finished().command, "ssh servidor");
}

#[test]
fn commands_run_over_ssh_are_left_alone() {
    let Some(sandbox) = Sandbox::new("noninteractive", "/bin/zsh", "/bin/bash") else { return };
    for line in ["ssh servidor 'echo directo'", "ssh -N servidor", "ssh -W x:22 servidor"] {
        sandbox.type_line(line);
        // The command finishes without the terminal ever being asked.
        let events_before = sandbox.events.lock().unwrap().clone();
        assert!(
            !events_before.iter().any(|event| matches!(event, ShellEvent::RemoteRequested { .. })),
            "{line}"
        );
        let block = sandbox.finished();
        assert_eq!(block.command, line);
        sandbox.prompt(ShellScope::Local);
    }
    assert!(sandbox.screen().contains("directo"), "{}", sandbox.screen());
}
