//! State of an open terminal window and its drawing.

use std::sync::Arc;
use std::time::Instant;

use beerminal_core::keys::Modifiers;
use beerminal_core::ports::{
    AiAccounts, AiProvider, Clipboard, Notifier, RemoteHostStore, ScrollRequest, SecretStore,
    Settings, SettingsSource, UrlOpener, WindowStateStore,
};
use beerminal_core::screen::{
    CellPixels, GridPoint, GridSize, PaneTree, ScreenSnapshot, StatusBar, TabBar,
};
use beerminal_core::theme::{Appearance, Palette, Theme};
use winit::dpi::LogicalSize;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{Theme as WindowTheme, Window};

use super::lineup::Lineup;
use super::messages::{settings_warning, WINDOW_TITLE};
use super::mouse::MouseState;
use super::notice::Notice;
use super::palette::PaletteState;
use super::prompt_keys::send_to_shell;
use super::settings_panel::SettingsPanel;
use super::status::StatusHit;
use super::tab::{Tab, TabFactory, TabGroup, TabId, TabRequest};
use super::AppEvent;
use crate::error::UiError;
use crate::gpu::Gpu;
use crate::render::{present_frame, Presented, TerminalRenderer};
use crate::services::{AiFactory, Services};

const INITIAL_WINDOW_SIZE: LogicalSize<f64> = LogicalSize::new(900.0, 560.0);

/// Everything that exists while the window is open.
pub(crate) struct Running {
    /// The tab being shown.
    pub(super) tab: Tab,
    /// The other terminals, and where the shown one goes among them.
    pub(super) lineup: Lineup<Tab>,
    /// While the tabs of last time are being reopened: what there is so
    /// far is not what to remember.
    pub(super) restoring: bool,
    pub(super) tab_factory: TabFactory,
    /// The tab bar as last drawn, to map clicks to tabs.
    pub(super) tab_bar: Option<TabBar>,
    /// The status bar as last drawn, to map clicks to its buttons.
    pub(super) status_bar: Option<StatusBar<StatusHit>>,
    /// The seconds of waiting for the assistant the status bar last showed.
    pub(super) status_second: Option<u64>,
    /// The terminal between the tab bar and the status bar, when shown.
    frame: ScreenSnapshot,
    /// The panes of the shown tab drawn together, when it has several.
    pub(super) body: ScreenSnapshot,
    /// How each tab with several panes is split.
    pub(super) layouts: Vec<(TabGroup, PaneTree<TabId>)>,
    /// Counts the times a terminal got the keyboard.
    pub(super) focus_clock: u64,
    pub(super) settings: Settings,
    pub(super) settings_source: Box<dyn SettingsSource>,
    pub(super) clipboard: Box<dyn Clipboard>,
    pub(super) opener: Box<dyn UrlOpener>,
    pub(super) remote_hosts: Box<dyn RemoteHostStore>,
    pub(super) notifier: Box<dyn Notifier>,
    pub(super) window_state: Box<dyn WindowStateStore>,
    /// The command palette, while it is open.
    pub(super) palette: Option<PaletteState>,
    /// The settings panel, while it is open.
    pub(super) settings_panel: Option<SettingsPanel>,
    pub(super) secrets: Arc<dyn SecretStore>,
    /// The credentials of the configured provider, as last looked up.
    pub(super) credentials: Option<super::settings_window::Credentials>,
    /// A theme chosen from the palette, shown instead of the configured one.
    pub(super) theme_override: Option<Theme>,
    /// Whether the window has the keyboard focus.
    pub(super) focused: bool,
    /// Whether macOS says nothing of the window can be seen (covered or
    /// minimised). Nothing is drawn or timed meanwhile.
    pub(super) occluded: bool,
    /// The provider the assistant asks, shared with the request thread.
    pub(super) ai_provider: Option<Arc<dyn AiProvider>>,
    pub(super) ai_factory: AiFactory,
    pub(super) ai_accounts: Arc<dyn AiAccounts>,
    /// Whether a browser sign-in is waiting for the user.
    pub(super) signing_in: bool,
    /// Wakes the window from other threads.
    pub(super) proxy: EventLoopProxy<AppEvent>,
    pub(super) appearance: Appearance,
    pub(super) scale: f32,
    /// The room for terminals: the window's grid minus the bars. A tab
    /// with several panes shares it among them.
    pub(super) grid: GridSize,
    /// Font size steps added with the zoom shortcuts.
    pub(super) zoom_steps: i32,
    pub(crate) modifiers: Modifiers,
    pub(super) cell: CellPixels,
    pub(super) mouse: MouseState,
    /// When the bell last sounded, to not ring it in bursts.
    pub(super) last_bell: Option<Instant>,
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
            notifier,
            window_state,
            update_checker,
            ai_factory,
            ai_accounts,
            secrets,
            patch_writer,
            session_factory,
            on_first_frame,
        } = services;
        let loaded = settings.load();
        let ai_provider = ai_factory(&loaded.config);
        let saved = if loaded.config.restore_session { window_state.load() } else { Vec::new() };
        let mut saved_tabs = saved.into_iter();
        let first = saved_tabs.next();

        let attributes = Window::default_attributes()
            .with_title(WINDOW_TITLE)
            .with_inner_size(INITIAL_WINDOW_SIZE);
        let window = event_loop
            .create_window(attributes)
            .map_err(|error| UiError::Window(error.to_string()))?;
        // Needed to receive text composed with dead keys (´ + a = á).
        window.set_ime_allowed(true);
        let scale = window.scale_factor() as f32;
        let focused = window.has_focus();
        let appearance = appearance_of(window.theme());

        let gpu = Gpu::new(Arc::new(window), event_loop)?;
        let config = &loaded.config;
        let mut renderer = TerminalRenderer::new(
            &gpu,
            &config.font_family,
            config.font_size * scale,
            config.line_height,
            config.padding * scale,
        )?;
        if config.tab_bar_always {
            renderer.set_header_extra(header_extra(renderer.layout().cell.height));
        }
        let (width, height) = gpu.size();
        let window_grid = renderer.layout().grid_for(width, height);
        renderer.set_footer(config.status_bar);
        let grid = terminal_grid(window_grid, config.tab_bar_always, config.status_bar);

        let cell = renderer.layout().cell;
        let mut tab_factory = TabFactory::new(
            session_factory,
            history_factory,
            files,
            patch_writer,
            home,
            proxy.clone(),
        );
        let mut tab = tab_factory.open(TabRequest {
            settings: &loaded,
            palette: &loaded.themes.for_appearance(appearance).palette,
            grid,
            cell,
            ai_provider: ai_provider.clone(),
            working_directory: first.as_ref().map(|tab| tab.first_leaf().clone()),
        })?;
        tab.notice = settings_warning(&loaded.warnings).map(Notice::info);
        let mut running = Self {
            tab,
            lineup: Lineup::alone(),
            restoring: false,
            tab_factory,
            tab_bar: None,
            status_bar: None,
            status_second: None,
            frame: ScreenSnapshot::new(grid),
            body: ScreenSnapshot::new(grid),
            layouts: Vec::new(),
            focus_clock: 0,
            settings: loaded,
            settings_source: settings,
            clipboard,
            opener,
            remote_hosts,
            notifier,
            window_state,
            palette: None,
            settings_panel: None,
            secrets,
            theme_override: None,
            focused,
            occluded: false,
            credentials: None,
            ai_provider,
            ai_factory,
            ai_accounts,
            signing_in: false,
            proxy,
            appearance,
            scale,
            grid,
            zoom_steps: 0,
            modifiers: Modifiers::NONE,
            cell,
            mouse: MouseState::default(),
            last_bell: None,
            renderer,
            on_first_frame,
            gpu,
        };
        if let Some(first) = &first {
            running.restore_panes(first)?;
        }
        running.restore_tabs(saved_tabs.collect())?;
        if running.settings.config.check_updates {
            super::updates::look_for_updates(update_checker, running.proxy.clone());
        }
        Ok(running)
    }

    pub(super) fn palette(&self) -> &Palette {
        let configured = self.settings.themes.for_appearance(self.appearance);
        &self.theme_override.as_ref().unwrap_or(configured).palette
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

    /// The grid that fits in the window, tab bar included.
    pub(super) fn window_grid(&self) -> GridSize {
        let (width, height) = self.gpu.size();
        self.renderer.layout().grid_for(width, height)
    }

    /// The room for terminals: the window's grid minus the bars.
    pub(super) fn terminal_grid(&self) -> GridSize {
        terminal_grid(self.window_grid(), self.bar_visible(), self.footer_visible())
    }

    /// Recomputes the grid for the current window, font and bars, and
    /// tells every session.
    pub(super) fn fit_grid(&mut self) -> Result<(), UiError> {
        // The tab bar is drawn taller than a row of text.
        let bar = self.bar_visible();
        let cell_height = self.renderer.layout().cell.height;
        self.renderer.set_header_extra(if bar { header_extra(cell_height) } else { 0.0 });
        self.renderer.set_footer(self.footer_visible());
        let grid = self.terminal_grid();
        let cell = self.renderer.layout().cell;
        let cell_changed = cell != self.cell;
        self.grid = grid;
        self.cell = cell;
        let sizes = self.pane_sizes();
        for tab in self.all_tabs() {
            let Some((_, size)) = sizes.iter().find(|(id, _)| *id == tab.id) else { continue };
            // Programs redraw when told about a resize, so only tell them about real ones.
            if *size != tab.grid || cell_changed {
                tab.grid = *size;
                tab.session.resize(*size, cell)?;
            }
        }
        self.request_redraw();
        Ok(())
    }

    /// Sends user input to the program and returns the view to the live screen.
    pub(crate) fn send(&mut self, bytes: Vec<u8>) -> Result<(), UiError> {
        send_to_shell(self.tab.session.as_ref(), bytes)?;
        Ok(())
    }

    pub(super) fn scroll(&mut self, request: ScrollRequest) {
        self.tab.session.scroll(request);
        self.request_redraw();
    }

    /// The characters of a visible row, as last drawn.
    pub(super) fn row_chars(&self, point: GridPoint) -> Vec<char> {
        self.tab.snapshot.row(point.row).iter().map(|cell| cell.ch).collect()
    }

    /// The window was covered or uncovered. What changed while nobody could
    /// see it is drawn when it shows again.
    pub(crate) fn occlusion_changed(&mut self, occluded: bool) {
        self.occluded = occluded;
        if !occluded {
            // Changes were not acknowledged while covered: listen again.
            let group = self.tab.group;
            for pane in self.all_tabs().filter(|pane| pane.group == group) {
                pane.content_seen();
            }
            self.request_redraw();
        }
    }

    pub(crate) fn draw(&mut self) -> Result<(), UiError> {
        if self.occluded {
            // Building a frame nobody will see costs as much as a visible one.
            return Ok(());
        }
        let palette_colors = self.palette().clone();
        let link_probe = self.link_probe();
        let mut panels = Vec::new();
        panels.extend(self.palette.as_ref().map(PaletteState::lines));
        panels.extend(self.settings_panel.as_ref().map(|panel| panel.lines(&self.settings.config)));
        self.tab.refresh(true, &panels, link_probe, &palette_colors)?;
        let split = self.draw_panes(&palette_colors)?;

        let cols = self.grid.cols;
        self.tab_bar = self
            .bar_visible()
            .then(|| TabBar::draw(&self.tab_labels(), cols, &palette_colors.tab_bar_style()));
        self.draw_status_bar(&palette_colors, cols);
        let header = self.tab_bar.as_ref().map(|bar| bar.cells.as_slice());
        let footer = self.status_bar.as_ref().map(|bar| bar.cells.as_slice());
        let body = if split { &self.body } else { &self.tab.snapshot };
        let frame = if header.is_none() && footer.is_none() {
            body
        } else {
            body.framed(header, footer, &mut self.frame);
            &self.frame
        };
        self.renderer.prepare(&self.gpu, frame, &palette_colors)?;

        match present_frame(&mut self.gpu, &mut self.renderer, palette_colors.background)? {
            Presented::Retry => self.request_redraw(),
            Presented::Hidden => {}
            Presented::Done => {
                if let Some(callback) = self.on_first_frame.take() {
                    callback();
                }
            }
        }
        Ok(())
    }
}

/// The grid left for a terminal in a `window` grid with the bars shown.
fn terminal_grid(window: GridSize, header: bool, footer: bool) -> GridSize {
    let bars = u16::from(header) + u16::from(footer);
    GridSize::new(window.cols, window.rows.saturating_sub(bars))
}

/// How much taller than a row of text the tab bar is, in whole pixels.
fn header_extra(cell_height: f32) -> f32 {
    (cell_height * 0.7).round()
}

pub(super) fn appearance_of(theme: Option<WindowTheme>) -> Appearance {
    match theme {
        Some(WindowTheme::Light) => Appearance::Light,
        Some(WindowTheme::Dark) | None => Appearance::Dark,
    }
}
