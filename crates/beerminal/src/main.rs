//! Beerminal entry point: builds the adapters and hands them to the interface.

#![forbid(unsafe_code)]

use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use beerminal_core::config::Config;
use beerminal_core::ports::{
    HistoryStore, NoHistory, NoRemoteHosts, NoWindowState, RemoteHostStore, TerminalSession,
    WindowStateStore,
};
use beerminal_infra::{
    enable_key_repeat, install_files, is_executable_file, starship_without, BackedUpWriter,
    BackgroundHistory, BoundedFileSystem, ConfigPaths, DataPaths, FileSettings, FileWindowState,
    KeychainSecrets, LocalFileSystem, SqliteHistory, SystemClipboard, SystemNotifier, SystemOpener,
};
use beerminal_term::{
    integration_files, BlockSpacing, IntegrationPaths, PtySession, SessionOptions, ShellCommand,
};
use beerminal_ui::{HistoryFactory, Services, SessionFactory};

/// When set, the time from launch to the first frame is printed to stderr.
const TRACE_VARIABLE: &str = "BEERMINAL_TRACE";
/// Overrides the configuration directory (default: `~/.config/beerminal`).
const CONFIG_DIR_VARIABLE: &str = "BEERMINAL_CONFIG_DIR";

fn main() -> ExitCode {
    let started = Instant::now();
    // Set by macOS when launched as an application bundle.
    if let Ok(bundle_id) = std::env::var("__CFBundleIdentifier") {
        enable_key_repeat(&bundle_id);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    // A login shell that is gone (uninstalled, say) must not keep the window from opening.
    let login_shell =
        std::env::var("SHELL").ok().filter(|shell| is_executable_file(Path::new(shell)));
    let config_paths = config_paths(home.as_deref());

    let integration = install_integration(home.as_deref());
    let history_factory = history_factory(home.as_deref());
    let starship = StarshipPaths::of_user(home.as_deref());
    let ui_home = home.clone();
    let data_home = home.clone();

    let session_factory: SessionFactory = Box::new(move |request| {
        let shell_path = request.config.shell.clone().or_else(|| login_shell.clone());
        let mut shell = ShellCommand::login(shell_path, home.clone());
        if let Some(directory) = request.working_directory.filter(|path| path.is_dir()) {
            shell.working_directory = Some(directory);
        }
        shell.env.extend(starship.without(&request.config.prompt_hidden_modules));
        let options = SessionOptions {
            scrollback_lines: request.config.scrollback_lines,
            block_spacing: BlockSpacing {
                before_output: request.config.lines_before_output,
                after_output: request.config.lines_after_output,
            },
            palette: request.palette,
            integration: integration.clone().filter(|_| request.config.shell_integration),
        };
        let session = PtySession::spawn(shell, request.grid, request.cell, options, request.sink)?;
        Ok(Box::new(session) as Box<dyn TerminalSession>)
    });

    // Set by script/bundle when it signs with a lasting identity: only then
    // can Keychain items belong to the application's signature.
    let secrets = Arc::new(match option_env!("BEERMINAL_SIGNED") {
        Some(_) => KeychainSecrets::owned_by_the_application(),
        None => KeychainSecrets::through_the_tool(),
    });
    let chatgpt_credentials =
        data_home.as_deref().map(|home| DataPaths::under_home(home).chatgpt_credentials);
    let ai = Arc::new(beerminal_ai::Ai::new(
        secrets.clone(),
        Arc::new(SystemOpener),
        data_home.clone(),
        chatgpt_credentials,
    ));
    let ai_providers = Arc::clone(&ai);
    let services = Services {
        settings: Box::new(FileSettings::new(config_paths)),
        clipboard: Box::new(SystemClipboard::new()),
        opener: Box::new(SystemOpener),
        // Questions about files are asked while typing: none may hang the window.
        files: Arc::new(BoundedFileSystem::new(Arc::new(LocalFileSystem))),
        home: ui_home,
        history_factory,
        remote_hosts: remote_hosts(data_home.as_deref()),
        notifier: Box::new(SystemNotifier),
        window_state: window_state(data_home.as_deref()),
        update_checker: Arc::new(beerminal_ai::GitHubReleases),
        // Credentials are read only when a request is made.
        ai_factory: Box::new(move |config| ai_providers.provider(config)),
        ai_accounts: ai,
        secrets,
        patch_writer: Arc::new(BackedUpWriter::new(patch_backups(data_home.as_deref()))),
        session_factory,
        on_first_frame: trace_first_frame(started),
    };

    match beerminal_ui::run(services) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("beerminal: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Where Starship's configuration is read from and where Beerminal keeps
/// its own copy of it.
struct StarshipPaths {
    /// The user's: `$STARSHIP_CONFIG`, or its usual place.
    source: Option<PathBuf>,
    copy: Option<PathBuf>,
}

impl StarshipPaths {
    const VARIABLE: &str = "STARSHIP_CONFIG";

    fn of_user(home: Option<&Path>) -> Self {
        let chosen = std::env::var_os(Self::VARIABLE).map(PathBuf::from);
        let usual = home.map(|home| home.join(".config").join("starship.toml"));
        let copy = home.map(|home| DataPaths::under_home(home).starship_config);
        // Started from one of its own shells, the variable names the copy.
        let source = chosen.filter(|path| Some(path) != copy.as_ref()).or(usual);
        Self { source, copy }
    }

    /// The variable that makes a new shell's Starship prompt leave
    /// `modules` out; nothing if there are none or the copy cannot be written.
    fn without(&self, modules: &[String]) -> Option<(String, String)> {
        if modules.is_empty() {
            return None;
        }
        let copy = starship_without(modules, self.source.as_deref(), self.copy.as_deref()?)?;
        Some((Self::VARIABLE.to_owned(), copy.to_string_lossy().into_owned()))
    }
}

/// Opens the history database; without it the terminal works, with a
/// history that lasts only for the session, or none at all. It is opened
/// with the first tab and shared by all: one connection and one thread,
/// however many tabs and panes there are.
fn history_factory(home: Option<&Path>) -> HistoryFactory {
    let database = home.map(|home| DataPaths::under_home(home).history_db);
    let shared: OnceCell<Option<BackgroundHistory>> = OnceCell::new();
    Box::new(move |config| {
        let opened = shared.get_or_init(|| open_history(database.as_deref(), config));
        match opened {
            Some(history) => Box::new(history.clone()) as Box<dyn HistoryStore>,
            None => Box::new(NoHistory),
        }
    })
}

fn open_history(database: Option<&Path>, config: &Config) -> Option<BackgroundHistory> {
    let limit = config.history_entries;
    let opened = match database {
        Some(path) => SqliteHistory::open(path, limit),
        None => SqliteHistory::in_memory(limit),
    };
    let store = opened
        .or_else(|error| {
            eprintln!("beerminal: history will not be saved: {error}");
            SqliteHistory::in_memory(limit)
        })
        .ok()?;
    // Each command is stored as it runs: off the thread that draws.
    BackgroundHistory::start(store).ok()
}

/// Where copies of files replaced by accepted patches are kept.
fn patch_backups(home: Option<&Path>) -> PathBuf {
    match home {
        Some(home) => DataPaths::under_home(home).patch_backups,
        None => std::env::temp_dir().join("beerminal-backups"),
    }
}

/// Where the open tabs are remembered; nowhere without a home directory.
fn window_state(home: Option<&Path>) -> Box<dyn WindowStateStore> {
    match home {
        Some(home) => Box::new(FileWindowState::new(DataPaths::under_home(home).window_state)),
        None => Box::new(NoWindowState),
    }
}

/// Opens the store of remembered answers about remote shells. Without it
/// the question is simply asked on every connection.
fn remote_hosts(home: Option<&Path>) -> Box<dyn RemoteHostStore> {
    let opened = home.map(|home| SqliteHistory::open(&DataPaths::under_home(home).history_db, 0));
    match opened {
        Some(Ok(store)) => Box::new(store),
        _ => Box::new(NoRemoteHosts),
    }
}

/// Writes the shell integration scripts to the user's data directory.
/// If that fails the terminal still works, just without integration.
fn install_integration(home: Option<&Path>) -> Option<IntegrationPaths> {
    let directory = DataPaths::under_home(home?).zsh_integration_dir;
    if let Err(error) = install_files(&directory, &integration_files()) {
        eprintln!("beerminal: shell integration disabled: {error}");
        return None;
    }
    Some(IntegrationPaths { directory, user_zdotdir: std::env::var("ZDOTDIR").ok() })
}

fn config_paths(home: Option<&Path>) -> ConfigPaths {
    match std::env::var_os(CONFIG_DIR_VARIABLE) {
        Some(dir) => ConfigPaths::in_dir(Path::new(&dir)),
        None => ConfigPaths::under_home(home.unwrap_or(Path::new("/"))),
    }
}

fn trace_first_frame(started: Instant) -> Option<Box<dyn FnOnce()>> {
    std::env::var_os(TRACE_VARIABLE)?;
    Some(Box::new(move || {
        eprintln!("beerminal: first frame after {} ms", started.elapsed().as_millis());
    }))
}
