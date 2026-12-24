//! The window event loop: routes events to the running terminal.

mod assist;
#[cfg(test)]
mod assist_tests;
mod assist_view;
mod assist_window;
mod autoscroll;
mod find;
mod hover;
mod keyboard;
mod lineup;
mod lookup;
mod messages;
mod mouse;
mod notice;
mod notify;
mod palette;
mod panes;
mod paste;
mod prompt;
mod prompt_complete;
mod prompt_keys;
mod prompt_offer;
#[cfg(test)]
mod prompt_tests;
mod prompt_view;
mod prompt_window;
mod restore;
mod running;
mod settings;
mod settings_panel;
mod settings_text;
mod settings_window;
mod status;
mod status_text;
mod tab;
mod tabs;
mod updates;

use std::time::Instant;

use beerminal_core::diagnosis::Diagnosis;
use beerminal_core::ports::{AiError, SessionEvent};
use winit::application::ApplicationHandler;
use winit::event::{Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

use crate::error::UiError;
use crate::input;
use crate::services::Services;
use running::Running;
use settings_window::Credentials;
use tab::TabId;

/// What can wake the window up besides the user.
#[derive(Debug)]
pub(crate) enum AppEvent {
    /// Something happened in the terminal session of a tab.
    Session(TabId, SessionEvent),
    /// The language model answered (or failed to) question `generation` of a tab.
    Diagnosis { tab: TabId, generation: u64, result: Result<Diagnosis, AiError> },
    /// Part of the explanation for question `generation` of a tab, as written so far.
    DiagnosisProgress { tab: TabId, generation: u64, preview: String },
    /// A sign-in to (or out of) an AI provider's account ended.
    Account(Result<String, AiError>),
    /// The Keychain answered whether it kept the API key typed in the panel.
    KeyStored(Result<(), String>),
    /// What credentials there are for a provider, looked up in the background.
    Credentials(Credentials),
    /// A version newer than this one has been published.
    NewVersion(String),
}

/// Opens the terminal window and blocks until it is closed.
pub fn run(services: Services) -> Result<(), UiError> {
    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .map_err(|error| UiError::EventLoop(error.to_string()))?;
    // Sleep until there is input or output: no periodic wake-ups.
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = App {
        proxy: event_loop.create_proxy(),
        services: Some(services),
        running: None,
        failure: None,
    };
    event_loop.run_app(&mut app).map_err(|error| UiError::EventLoop(error.to_string()))?;
    app.failure.map_or(Ok(()), Err)
}

struct App {
    proxy: EventLoopProxy<AppEvent>,
    services: Option<Services>,
    running: Option<Running>,
    failure: Option<UiError>,
}

impl App {
    /// Deals with an error raised while handling an event. A session that
    /// could not be started or written to is that tab's problem: it is told
    /// to the user and the other tabs live on. Anything else (the window,
    /// the graphics device) leaves nothing to show it on.
    fn handle(&mut self, event_loop: &ActiveEventLoop, error: UiError) {
        match (error, &mut self.running) {
            (UiError::Session(error), Some(running)) => running.report_session_error(&error),
            (error, _) => self.fail(event_loop, error),
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: UiError) {
        self.failure = Some(error);
        event_loop.exit();
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(services) = self.services.take() else {
            return;
        };
        match Running::start(event_loop, services, self.proxy.clone()) {
            Ok(running) => self.running = Some(running),
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(running) = &self.running {
            running.save_state();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // The only timers: while a selection is dragged past an edge, and
        // while the status bar counts the wait for the assistant.
        let wake = self.running.as_mut().and_then(|running| {
            let now = Instant::now();
            let scroll = running.autoscroll_tick(now);
            let status = running.status_tick(now);
            scroll.into_iter().chain(status).min()
        });
        event_loop.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        let Some(running) = &mut self.running else { return };
        let result = match event {
            AppEvent::Diagnosis { tab, generation, result } => {
                running.in_tab(tab, |running| running.diagnosis_arrived(generation, result))
            }
            AppEvent::DiagnosisProgress { tab, generation, preview } => {
                running.in_tab(tab, |running| {
                    running.diagnosis_progressed(generation, preview);
                    Ok(())
                })
            }
            AppEvent::Account(result) => {
                running.account_finished(result);
                Ok(())
            }
            AppEvent::KeyStored(result) => {
                running.key_stored_finished(result);
                Ok(())
            }
            AppEvent::Credentials(credentials) => {
                running.credentials_checked(credentials);
                Ok(())
            }
            AppEvent::NewVersion(version) => {
                running.new_version(&version);
                Ok(())
            }
            AppEvent::Session(tab, event) => running.session_event(tab, event).map(|close| {
                if close {
                    event_loop.exit();
                }
            }),
        };
        if let Err(error) = result {
            self.handle(event_loop, error);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(running) = &mut self.running else {
            return;
        };
        let result = match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                Ok(())
            }
            WindowEvent::Resized(size) => running.resize(size.width, size.height),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                running.scale_changed(scale_factor as f32)
            }
            WindowEvent::RedrawRequested => running.draw(),
            WindowEvent::Occluded(occluded) => {
                running.occlusion_changed(occluded);
                Ok(())
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                running.modifiers_changed(input::modifiers(modifiers.state()));
                Ok(())
            }
            WindowEvent::KeyboardInput { event, .. } => running.key(&event).map(|close| {
                if close {
                    event_loop.exit()
                }
            }),
            WindowEvent::Ime(Ime::Commit(text)) => running.text_input(text),
            WindowEvent::CursorMoved { position, .. } => {
                running.pointer_moved(position.x, position.y)
            }
            WindowEvent::CursorLeft { .. } => {
                running.pointer_left();
                Ok(())
            }
            WindowEvent::MouseInput { state, button, .. } => running.mouse_button(state, button),
            WindowEvent::MouseWheel { delta, .. } => running.wheel(delta),
            WindowEvent::DroppedFile(file) => running.file_dropped(&file),
            WindowEvent::Focused(focused) => running.focus_changed(focused),
            WindowEvent::ThemeChanged(theme) => running.system_theme_changed(theme),
            _ => Ok(()),
        };
        if let Err(error) = result {
            self.handle(event_loop, error);
        }
    }
}
