//! The window event loop: routes events to the running terminal.

mod keyboard;
mod lookup;
mod messages;
mod mouse;
mod notice;
mod paste;
mod prompt;
mod prompt_complete;
#[cfg(test)]
mod prompt_tests;
mod prompt_window;
mod running;
mod settings;

use beerminal_core::ports::SessionEvent;
use beerminal_core::screen::sanitize_title;
use winit::application::ApplicationHandler;
use winit::event::{Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::WindowId;

use crate::error::UiError;
use crate::input;
use crate::services::Services;
use messages::WINDOW_TITLE;
use running::Running;

/// Opens the terminal window and blocks until it is closed.
pub fn run(services: Services) -> Result<(), UiError> {
    let event_loop = EventLoop::<SessionEvent>::with_user_event()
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
    proxy: EventLoopProxy<SessionEvent>,
    services: Option<Services>,
    running: Option<Running>,
    failure: Option<UiError>,
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: UiError) {
        self.failure = Some(error);
        event_loop.exit();
    }
}

impl ApplicationHandler<SessionEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Some(services) = self.services.take() else {
            return;
        };
        match Running::start(event_loop, services, self.proxy.clone()) {
            Ok(running) => self.running = Some(running),
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: SessionEvent) {
        let Some(running) = &mut self.running else {
            return;
        };
        match event {
            SessionEvent::ContentChanged => running.request_redraw(),
            SessionEvent::TitleChanged(title) => {
                let title = sanitize_title(&title);
                running.set_title(if title.is_empty() { WINDOW_TITLE } else { &title });
            }
            SessionEvent::Exited => event_loop.exit(),
            SessionEvent::Bell => {}
            SessionEvent::Shell(event) => {
                if let Err(error) = running.shell_event(*event) {
                    self.fail(event_loop, error);
                }
            }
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
            WindowEvent::ModifiersChanged(modifiers) => {
                running.modifiers = input::modifiers(modifiers.state());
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
            WindowEvent::MouseInput { state, button, .. } => running.mouse_button(state, button),
            WindowEvent::MouseWheel { delta, .. } => running.wheel(delta),
            WindowEvent::Focused(focused) => running.focus_changed(focused),
            WindowEvent::ThemeChanged(theme) => running.system_theme_changed(theme),
            _ => Ok(()),
        };
        if let Err(error) = result {
            self.fail(event_loop, error);
        }
    }
}
