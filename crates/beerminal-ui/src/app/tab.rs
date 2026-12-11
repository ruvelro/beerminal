//! One tab: a shell session and everything the window knows about it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use beerminal_core::history::HistoryService;
use beerminal_core::links::underline_link_at;
use beerminal_core::ports::{
    AiProvider, EventSink, FileSystem, PatchWriter, SessionEvent, Settings, TerminalSession,
};
use beerminal_core::screen::{
    overlay_notice, overlay_panel, CellPixels, GridPoint, GridSize, PanelLine, ScreenSnapshot,
    SplitDirection,
};
use beerminal_core::shell::{ShellContext, ShellScope};
use beerminal_core::theme::{paint_block_cursor, Palette};
use winit::event_loop::EventLoopProxy;

use super::assist::Assistant;
use super::find::FindBar;
use super::messages::UNTITLED_TAB;
use super::notice::Notice;
use super::prompt::PromptController;
use super::status::TabStatus;
use super::AppEvent;
use crate::error::UiError;
use crate::services::{HistoryFactory, SessionFactory, SessionRequest};

/// Identifies a tab for as long as the window lives; never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TabId(u64);

/// The terminals that share a place in the tab bar: one, or several panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TabGroup(u64);

#[cfg(test)]
impl TabGroup {
    pub(super) fn for_tests(number: u64) -> Self {
        Self(number)
    }
}

pub(crate) struct Tab {
    pub(super) id: TabId,
    /// The tab of the bar this terminal is a pane of.
    pub(super) group: TabGroup,
    /// How the panes of its tab share the window.
    pub(super) direction: SplitDirection,
    /// The size its session was last told.
    pub(super) grid: GridSize,
    /// When it last got the keyboard, as a count that only grows.
    pub(super) focused_at: u64,
    pub(super) session: Box<dyn TerminalSession>,
    pub(super) snapshot: ScreenSnapshot,
    pub(super) prompt: PromptController,
    pub(super) assistant: Assistant,
    pub(super) notice: Option<Notice>,
    /// The search of the output being typed, if open.
    pub(super) find: Option<FindBar>,
    /// The title set by the program, already sanitized; empty if none.
    pub(super) title: String,
    /// The local shell's current directory, as last reported.
    pub(super) cwd: Option<PathBuf>,
    /// Something happened here while another tab was being looked at.
    pub(super) attention: bool,
    /// What the status bar tells about this tab.
    pub(super) status: TabStatus,
    /// Set by the session's thread when it has told the window that the
    /// screen changed, and cleared by the window when it takes note. While
    /// set, further changes are not announced: a program that floods the
    /// terminal produces one wake-up per look, not one per read.
    content_announced: Arc<AtomicBool>,
}

impl Tab {
    /// What the tab bar and the window title show for this tab.
    pub(super) fn label(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        let folder = self.cwd.as_deref().and_then(|cwd| cwd.file_name());
        folder.map_or_else(|| UNTITLED_TAB.to_owned(), |name| name.to_string_lossy().into_owned())
    }

    /// The window is about to look at this tab's screen: later changes must
    /// be announced again. To be called before the screen is read.
    pub(super) fn content_seen(&self) {
        self.content_announced.store(false, Ordering::Release);
    }

    /// Reads the screen of the session and draws over it what the window
    /// adds: the line being edited, `panels` at the bottom, the link under
    /// the pointer, the cursor of the pane with the keyboard and the notice.
    pub(super) fn refresh(
        &mut self,
        focused: bool,
        panels: &[Vec<PanelLine>],
        link: Option<GridPoint>,
        palette: &Palette,
    ) -> Result<(), UiError> {
        self.session.snapshot(&mut self.snapshot);
        self.prompt.overlay(&mut self.snapshot);
        // Drawing may have looked at files of a remote machine; ask for them.
        self.prompt.send_queries(self.session.as_ref())?;
        if let Some(lines) = self.assistant.lines(usize::from(self.snapshot.size().cols)) {
            overlay_panel(&mut self.snapshot, &lines);
        }
        for lines in panels {
            overlay_panel(&mut self.snapshot, lines);
        }
        if let Some(point) = link {
            underline_link_at(&mut self.snapshot, point);
        }
        if focused {
            paint_block_cursor(&mut self.snapshot, palette);
        }
        match (&self.find, &self.notice) {
            (Some(find), _) => overlay_notice(&mut self.snapshot, &find.text()),
            (None, Some(notice)) => overlay_notice(&mut self.snapshot, notice.text()),
            (None, None) => {}
        }
        Ok(())
    }

    /// Remembers where the local shell is, to open new tabs there.
    pub(super) fn note_context(&mut self, context: &ShellContext) {
        if context.scope == ShellScope::Local {
            if let Some(cwd) = &context.cwd {
                self.cwd = Some(PathBuf::from(cwd));
            }
        }
    }
}

/// What a new tab needs that depends on the window's current state.
pub(super) struct TabRequest<'a> {
    pub settings: &'a Settings,
    pub palette: &'a Palette,
    pub grid: GridSize,
    pub cell: CellPixels,
    pub ai_provider: Option<Arc<dyn AiProvider>>,
    pub working_directory: Option<PathBuf>,
}

/// Opens tabs: owns the adapters every tab gets a share of.
pub(super) struct TabFactory {
    session_factory: SessionFactory,
    history_factory: HistoryFactory,
    files: Arc<dyn FileSystem>,
    patch_writer: Arc<dyn PatchWriter>,
    home: Option<PathBuf>,
    proxy: EventLoopProxy<AppEvent>,
    next_id: u64,
}

impl TabFactory {
    pub(super) fn new(
        session_factory: SessionFactory,
        history_factory: HistoryFactory,
        files: Arc<dyn FileSystem>,
        patch_writer: Arc<dyn PatchWriter>,
        home: Option<PathBuf>,
        proxy: EventLoopProxy<AppEvent>,
    ) -> Self {
        Self { session_factory, history_factory, files, patch_writer, home, proxy, next_id: 0 }
    }

    pub(super) fn open(&mut self, request: TabRequest<'_>) -> Result<Tab, UiError> {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let config = &request.settings.config;

        let proxy = self.proxy.clone();
        let content_announced = Arc::new(AtomicBool::new(false));
        let announced = Arc::clone(&content_announced);
        let sink: EventSink = Arc::new(move |event| {
            let repeated = matches!(event, SessionEvent::ContentChanged)
                && announced.swap(true, Ordering::AcqRel);
            if !repeated {
                // Fails only when the window is already closing.
                let _ = proxy.send_event(AppEvent::Session(id, event));
            }
        });
        let session = (self.session_factory)(SessionRequest {
            grid: request.grid,
            cell: request.cell,
            config: config.clone(),
            palette: request.palette.clone(),
            sink,
            working_directory: request.working_directory.clone(),
        })?;
        let history = HistoryService::new((self.history_factory)(config), config.redact_history);
        Ok(Tab {
            id,
            group: TabGroup(id.0),
            direction: SplitDirection::default(),
            grid: request.grid,
            focused_at: 0,
            session,
            snapshot: ScreenSnapshot::new(request.grid),
            prompt: PromptController::new(history, Arc::clone(&self.files), self.home.clone()),
            assistant: Assistant::new(request.ai_provider, Arc::clone(&self.patch_writer)),
            notice: None,
            find: None,
            title: String::new(),
            cwd: request.working_directory,
            attention: false,
            status: TabStatus::default(),
            content_announced,
        })
    }
}
