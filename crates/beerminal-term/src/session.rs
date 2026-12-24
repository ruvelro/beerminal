//! A shell running on a PTY with an emulated screen.

use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use alacritty_terminal::event::OnResize;
use alacritty_terminal::index::Side;
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::tty::{self, Pty};
use beerminal_core::block::Block;
use beerminal_core::ports::{
    CellSide, EventSink, FindDirection, ScrollRequest, SelectionKind, SessionError, TerminalSession,
};
use beerminal_core::screen::{CellPixels, GridPoint, GridSize, ScreenSnapshot};
use beerminal_core::shell::SessionNonce;
use beerminal_core::theme::Palette;

use crate::dimensions::window_size;
use crate::emulator::{BlockSpacing, Emulator};
use crate::integration::{random_nonce, IntegrationPaths, ShellKind};
use crate::io::{make_blocking, run_reader, run_writer};
use crate::listener::SessionListener;
use crate::shell::ShellCommand;

/// Settings of a session that do not depend on the window.
#[derive(Debug, Clone)]
pub struct SessionOptions {
    pub scrollback_lines: usize,
    /// Empty rows left around the output of each command.
    pub block_spacing: BlockSpacing,
    /// Colors reported to programs that query them.
    pub palette: Palette,
    /// Where the shell integration is installed; `None` disables it.
    pub integration: Option<IntegrationPaths>,
}

/// A live terminal session backed by a local PTY.
pub struct PtySession {
    emulator: Arc<FairMutex<Emulator>>,
    input: Sender<Vec<u8>>,
    listener: SessionListener,
    /// Dropping the PTY hangs up the shell, which ends the I/O threads.
    /// `None` only once the session is being dropped.
    pty: Mutex<Option<Pty>>,
}

impl Drop for PtySession {
    /// Hanging up waits for the shell to end, and a shell may take its time
    /// (or ignore the hang-up): that wait must not be the window's.
    fn drop(&mut self) {
        let pty = self.pty.lock().unwrap_or_else(PoisonError::into_inner).take();
        // If no thread can be started, the PTY is dropped right here.
        let _ = std::thread::Builder::new().name("pty-close".to_owned()).spawn(move || drop(pty));
    }
}

impl std::fmt::Debug for PtySession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PtySession").finish_non_exhaustive()
    }
}

impl PtySession {
    /// Starts `command` on a new PTY. Events are reported through `sink`
    /// from a background thread.
    pub fn spawn(
        mut command: ShellCommand,
        size: GridSize,
        cell: CellPixels,
        options: SessionOptions,
        sink: EventSink,
    ) -> Result<Self, SessionError> {
        let nonce = integrate(&mut command, options.integration.as_ref());

        let (input, input_queue) = channel();
        let listener = SessionListener::new(Arc::clone(&sink), options.palette, input.clone());
        let emulator = Emulator::new(
            size,
            options.scrollback_lines,
            options.block_spacing,
            nonce,
            listener.clone(),
        );
        let emulator = Arc::new(FairMutex::new(emulator));

        let pty = tty::new(&command.into_pty_options(), window_size(size, cell), 0)
            .map_err(spawn_error)?;
        make_blocking(pty.file()).map_err(spawn_error)?;
        let reader = pty.file().try_clone().map_err(spawn_error)?;
        let writer = pty.file().try_clone().map_err(spawn_error)?;

        let reader_emulator = Arc::clone(&emulator);
        spawn_thread("pty-reader", move || run_reader(reader, reader_emulator, sink))?;
        spawn_thread("pty-writer", move || run_writer(writer, input_queue))?;

        Ok(Self { emulator, input, listener, pty: Mutex::new(Some(pty)) })
    }

    /// The most recent command block reported by the shell integration.
    #[must_use]
    pub fn last_block(&self) -> Option<Block> {
        self.emulator.lock().last_block()
    }
}

impl TerminalSession for PtySession {
    fn write_input(&self, bytes: Vec<u8>) -> Result<(), SessionError> {
        self.input.send(bytes).map_err(|_| SessionError::Closed)
    }

    fn resize(&self, size: GridSize, cell: CellPixels) -> Result<(), SessionError> {
        self.emulator.lock().resize(size);
        if let Some(pty) = self.pty.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            pty.on_resize(window_size(size, cell));
        }
        Ok(())
    }

    fn scroll(&self, request: ScrollRequest) {
        self.emulator.lock().scroll_display(request);
    }

    fn snapshot(&self, snapshot: &mut ScreenSnapshot) {
        self.emulator.lock().snapshot(snapshot);
    }

    fn begin_selection(&self, point: GridPoint, side: CellSide, kind: SelectionKind) {
        let kind = match kind {
            SelectionKind::Cell => SelectionType::Simple,
            SelectionKind::Word => SelectionType::Semantic,
            SelectionKind::Line => SelectionType::Lines,
        };
        let mut emulator = self.emulator.lock();
        let start = emulator.term_point(point);
        emulator.term.selection = Some(Selection::new(kind, start, term_side(side)));
    }

    fn extend_selection(&self, point: GridPoint, side: CellSide) {
        let mut emulator = self.emulator.lock();
        let end = emulator.term_point(point);
        if let Some(selection) = emulator.term.selection.as_mut() {
            selection.update(end, term_side(side));
        }
    }

    fn clear_selection(&self) {
        self.emulator.lock().term.selection = None;
    }

    fn selection_text(&self) -> Option<String> {
        self.emulator.lock().term.selection_to_string().filter(|text| !text.is_empty())
    }

    fn find(&self, text: &str, direction: FindDirection) -> bool {
        self.emulator.lock().find(text, direction)
    }

    fn answer_remote(&self, integrate: bool) -> Result<(), SessionError> {
        let mut emulator = self.emulator.lock();
        // The reply goes to the shell's `read`, which is waiting on the keyboard
        // channel; with no request pending nothing may be typed into the shell.
        let reply = if integrate {
            match random_nonce() {
                Ok(nonce) if emulator.accept_remote(nonce.clone()) => nonce.as_str().to_owned(),
                Ok(_) => return Ok(()),
                Err(_) if emulator.reject_remote() => "-".to_owned(),
                Err(_) => return Ok(()),
            }
        } else if emulator.reject_remote() {
            "-".to_owned()
        } else {
            return Ok(());
        };
        drop(emulator);
        self.input.send(format!("{reply}\n").into_bytes()).map_err(|_| SessionError::Closed)
    }

    fn block_output(&self, block_id: u64) -> Option<String> {
        self.emulator.lock().block_output(block_id)
    }

    fn set_palette(&self, palette: &Palette) {
        self.listener.set_palette(palette.clone());
    }
}

/// Prepares `command` to load the shell integration, if its shell supports
/// it. Returns the nonce the shell will sign its marks with.
fn integrate(command: &mut ShellCommand, paths: Option<&IntegrationPaths>) -> Option<SessionNonce> {
    let paths = paths?;
    let kind = ShellKind::of(&command.program)?;
    // Integration needs a secret nonce; without a random source it stays off.
    let nonce = random_nonce().ok()?;
    command.env.extend(paths.environment(kind, &nonce));
    if let Some(arguments) = paths.arguments(kind) {
        command.args = arguments;
    }
    Some(nonce)
}

fn spawn_thread(name: &str, body: impl FnOnce() + Send + 'static) -> Result<(), SessionError> {
    std::thread::Builder::new().name(name.to_owned()).spawn(body).map(drop).map_err(spawn_error)
}

fn spawn_error(error: std::io::Error) -> SessionError {
    SessionError::Spawn(error.to_string())
}

fn term_side(side: CellSide) -> Side {
    match side {
        CellSide::Left => Side::Left,
        CellSide::Right => Side::Right,
    }
}
