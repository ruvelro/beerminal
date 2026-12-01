//! State of an open terminal window and its drawing.

use std::sync::Arc;

use beerminal_core::history::HistoryService;
use beerminal_core::keys::Modifiers;
use beerminal_core::ports::{
    AiProvider, Clipboard, EventSink, RemoteHostStore, ScrollRequest, Settings, SettingsSource,
    TerminalSession, UrlOpener,
};
use beerminal_core::screen::{
    overlay_notice, overlay_panel, CellPixels, GridPoint, GridSize, ScreenSnapshot,
};
use beerminal_core::theme::{paint_block_cursor, Appearance, Palette};
use winit::dpi::LogicalSize;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{Theme as WindowTheme, Window};

use super::assist::Assistant;
use super::messages::{settings_warning, WINDOW_TITLE};
use super::mouse::MouseState;
use super::notice::Notice;
use super::prompt::{send_to_shell, PromptController};
use super::AppEvent;
use crate::error::UiError;
use crate::gpu::Gpu;
use crate::render::{present_frame, Presented, TerminalRenderer};
use crate::services::{AiFactory, Services, SessionRequest};

const INITIAL_WINDOW_SIZE: LogicalSize<f64> = LogicalSize::new(900.0, 560.0);

/// Everything that exists while the window is open.
pub(crate) struct Running {
    pub(super) session: Box<dyn TerminalSession>,
    pub(super) snapshot: ScreenSnapshot,
    pub(super) settings: Settings,
    pub(super) settings_source: Box<dyn SettingsSource>,
    pub(super) clipboard: Box<dyn Clipboard>,
    pub(super) opener: Box<dyn UrlOpener>,
    pub(super) remote_hosts: Box<dyn RemoteHostStore>,
    pub(super) assistant: Assistant,
    /// The provider the assistant asks, shared with the request thread.
    pub(super) ai_provider: Option<Arc<dyn AiProvider>>,
    pub(super) ai_factory: AiFactory,
    /// Wakes the window from other threads.
    pub(super) proxy: EventLoopProxy<AppEvent>,
    pub(super) prompt: PromptController,
    pub(super) appearance: Appearance,
    pub(super) scale: f32,
    /// Font size steps added with the zoom shortcuts.
    pub(super) zoom_steps: i32,
    pub(crate) modifiers: Modifiers,
    pub(super) grid: GridSize,
    cell: CellPixels,
    pub(super) mouse: MouseState,
    pub(super) notice: Option<Notice>,
    pub(super) renderer: TerminalRenderer,
    on_first_frame: Option<Box<dyn FnOnce()>>,
    // Declared last: the window must outlive everything that draws into it.
    pub(super) gpu: Gpu,
}

impl Running {
    pub(crate) fn start(
        event_loop: &ActiveEventLoop,
        services: Services,
        proxy: EventLoopProxy<AppEvent>,
    ) -> Result<Self, UiError> {
        let Services {
            mut settings,
            clipboard,
            opener,
            files,
            home,
            history_factory,
            remote_hosts,
            ai_factory,
            patch_writer,
            session_factory,
            on_first_frame,
        } = services;
        let loaded = settings.load();
        let ai_provider = ai_factory(&loaded.config);
        let history =
            HistoryService::new(history_factory(&loaded.config), loaded.config.redact_history);

        let attributes = Window::default_attributes()
            .with_title(WINDOW_TITLE)
            .with_inner_size(INITIAL_WINDOW_SIZE);
        let window = event_loop
            .create_window(attributes)
            .map_err(|error| UiError::Window(error.to_string()))?;
        // Needed to receive text composed with dead keys (´ + a = á).
        window.set_ime_allowed(true);
        let scale = window.scale_factor() as f32;
        let appearance = appearance_of(window.theme());

        let gpu = Gpu::new(Arc::new(window), event_loop)?;
        let config = &loaded.config;
        let renderer = TerminalRenderer::new(
            &gpu,
            &config.font_family,
            config.font_size * scale,
            config.padding * scale,
        )?;
        let (width, height) = gpu.size();
        let grid = renderer.layout().grid_for(width, height);

        let session_proxy = proxy.clone();
        let sink: EventSink = Arc::new(move |event| {
            // Fails only when the window is already closing.
            let _ = session_proxy.send_event(AppEvent::Session(event));
        });
        let session = session_factory(SessionRequest {
            grid,
            cell: renderer.layout().cell,
            config: config.clone(),
            palette: loaded.themes.for_appearance(appearance).palette.clone(),
            sink,
        })?;

        let cell = renderer.layout().cell;
        let notice = settings_warning(&loaded.warnings).map(Notice::info);
        Ok(Self {
            session,
            snapshot: ScreenSnapshot::new(grid),
            settings: loaded,
            settings_source: settings,
            clipboard,
            opener,
            remote_hosts,
            assistant: Assistant::new(ai_provider.clone(), patch_writer),
            ai_provider,
            ai_factory,
            proxy,
            prompt: PromptController::new(history, files, home),
            appearance,
            scale,
            zoom_steps: 0,
            modifiers: Modifiers::NONE,
            grid,
            cell,
            mouse: MouseState::default(),
            notice,
            renderer,
            on_first_frame,
            gpu,
        })
    }

    pub(super) fn palette(&self) -> &Palette {
        &self.settings.themes.for_appearance(self.appearance).palette
    }

    pub(crate) fn request_redraw(&self) {
        self.gpu.window().request_redraw();
    }

    pub(crate) fn set_title(&self, title: &str) {
        self.gpu.window().set_title(title);
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) -> Result<(), UiError> {
        self.gpu.resize(width, height);
        self.fit_grid()
    }

    /// Recomputes the grid for the current window and font, and tells the session.
    pub(super) fn fit_grid(&mut self) -> Result<(), UiError> {
        let (width, height) = self.gpu.size();
        let layout = *self.renderer.layout();
        let grid = layout.grid_for(width, height);
        // Programs redraw when told about a resize, so only tell them about real ones.
        if grid != self.grid || layout.cell != self.cell {
            self.grid = grid;
            self.cell = layout.cell;
            self.session.resize(grid, layout.cell)?;
        }
        self.request_redraw();
        Ok(())
    }

    /// Sends user input to the program and returns the view to the live screen.
    pub(crate) fn send(&mut self, bytes: Vec<u8>) -> Result<(), UiError> {
        send_to_shell(self.session.as_ref(), bytes)?;
        Ok(())
    }

    pub(super) fn scroll(&mut self, request: ScrollRequest) {
        self.session.scroll(request);
        self.request_redraw();
    }

    /// The characters of a visible row, as last drawn.
    pub(super) fn row_chars(&self, point: GridPoint) -> Vec<char> {
        self.snapshot.row(point.row).iter().map(|cell| cell.ch).collect()
    }

    pub(crate) fn draw(&mut self) -> Result<(), UiError> {
        let palette = self.palette().clone();
        self.session.snapshot(&mut self.snapshot);
        self.prompt.overlay(&mut self.snapshot);
        // Drawing may have looked at files of a remote machine; ask for them.
        self.prompt.send_queries(self.session.as_ref())?;
        if let Some(lines) = self.assistant.lines(usize::from(self.snapshot.size().cols)) {
            overlay_panel(&mut self.snapshot, &lines);
        }
        paint_block_cursor(&mut self.snapshot, &palette);
        if let Some(notice) = &self.notice {
            overlay_notice(&mut self.snapshot, notice.text());
        }
        self.renderer.prepare(&self.gpu, &self.snapshot, &palette)?;

        match present_frame(&mut self.gpu, &mut self.renderer, palette.background)? {
            Presented::Retry => self.request_redraw(),
            Presented::Done => {
                if let Some(callback) = self.on_first_frame.take() {
                    callback();
                }
            }
        }
        Ok(())
    }
}

pub(super) fn appearance_of(theme: Option<WindowTheme>) -> Appearance {
    match theme {
        Some(WindowTheme::Light) => Appearance::Light,
        Some(WindowTheme::Dark) | None => Appearance::Dark,
    }
}
