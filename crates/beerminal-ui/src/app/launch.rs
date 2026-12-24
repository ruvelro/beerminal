//! Opening the window: everything that has to exist before the first frame.

use std::sync::Arc;

use beerminal_core::keys::Modifiers;
use beerminal_core::screen::ScreenSnapshot;
use winit::dpi::LogicalSize;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window;

use super::super::lineup::Lineup;
use super::super::messages::{settings_warning, WINDOW_TITLE};
use super::super::mouse::MouseState;
use super::super::notice::Notice;
use super::super::tab::{TabFactory, TabRequest};
use super::super::AppEvent;
use super::{appearance_of, header_extra, terminal_grid, Running};
use crate::error::UiError;
use crate::gpu::Gpu;
use crate::render::TerminalRenderer;
use crate::services::Services;

const INITIAL_WINDOW_SIZE: LogicalSize<f64> = LogicalSize::new(900.0, 560.0);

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
            super::super::updates::look_for_updates(update_checker, running.proxy.clone());
        }
        Ok(running)
    }
}
