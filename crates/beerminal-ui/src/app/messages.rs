//! Texts shown to the user.

use std::time::Duration;

use beerminal_core::keys::{AppCommand, Shortcuts};
use beerminal_core::paste::PasteRisk;

pub(crate) const WINDOW_TITLE: &str = "🍺 Beerminal";
/// Shown for a tab that has no title and no known directory.
pub(crate) const UNTITLED_TAB: &str = "terminal";

pub(crate) fn new_version(version: &str, current: &str) -> String {
    format!(
        "Hay una versión nueva de Beerminal: {version} (tienes la {current}) · \
         github.com/ruvelro/beerminal/releases"
    )
}
pub(crate) const SPLIT_NO_ROOM: &str = "No cabe otro panel: agranda la ventana o cierra uno (⌘W)";

pub(crate) fn paste_confirmation(risk: PasteRisk) -> String {
    let what = match (risk.lines, risk.has_control_characters) {
        (1, true) => "texto con caracteres de control".to_owned(),
        (1, false) => "una línea con salto final".to_owned(),
        (lines, true) => format!("{lines} líneas con caracteres de control"),
        (lines, false) => format!("{lines} líneas"),
    };
    format!("¿Pegar {what}?  Intro: pegar · Esc: cancelar")
}

pub(crate) fn settings_warning(warnings: &[String]) -> Option<String> {
    let first = warnings.first()?;
    let more = match warnings.len() - 1 {
        0 => String::new(),
        extra => format!(" (y {extra} más)"),
    };
    Some(format!("Configuración: {first}{more}"))
}

pub(crate) const CLIPBOARD_FAILED: &str = "No se pudo copiar al portapapeles";

pub(crate) fn integrate_remote_question(destination: &str) -> String {
    format!("¿Integrar la shell de «{destination}»?  Intro: sí · Esc: no (se recordará)")
}

pub(crate) const NOTHING_TO_DIAGNOSE: &str = "No hay ningún comando fallido que explicar";
pub(crate) const NOTHING_TO_UNDO: &str = "No hay ningún cambio que deshacer";
pub(crate) const AI_NOT_CONFIGURED: &str =
    "La IA no está configurada: elige el proveedor en Ajustes (⌘,)";
pub(crate) const NO_REMOTE_PATCHES: &str = "En un servidor no se aplican cambios de archivos";
pub(crate) const CONFIRM_SEND: &str =
    "⌘Intro: enviar (se recordará) · ↑↓: ver todo · Esc: cancelar";
pub(crate) const ACCEPT_COMMAND: &str = "Intro: poner el comando en la línea · Esc: cerrar";
pub(crate) const ACCEPT_PATCH: &str = "⌘Intro: aplicar el cambio · ↑↓: ver todo · Esc: cerrar";
pub(crate) const CLOSE_ANSWER: &str = "Esc: cerrar";
pub(crate) const COMMAND_COPIED: &str =
    "El comando tiene varias líneas y aquí se ejecutaría al colocarlo: copiado al portapapeles";
pub(crate) const COMMAND_NOT_PLACED: &str =
    "El comando tiene varias líneas y aquí se ejecutaría al colocarlo: no se ha colocado";

pub(crate) fn diagnosis_offer(exit_code: i32) -> String {
    format!("✗ código {exit_code} · ⌘I: explicar con IA")
}

pub(crate) fn waiting_for(label: &str) -> String {
    format!("Consultando a {label}… · Esc: cancelar")
}

pub(crate) fn will_send_to(label: &str) -> String {
    format!("Se enviará a {label}:")
}

pub(crate) fn answer_from(label: &str) -> String {
    format!("IA · {label}")
}

pub(crate) fn dangerous_command(reason: &str) -> String {
    format!("⚠ Revísalo antes de ejecutarlo: {reason}")
}

pub(crate) fn sensitive_file(reason: &str) -> String {
    format!("⚠ Revísalo antes de aplicarlo: {reason}")
}

/// A tab's shell could not be started or no longer listens.
pub(crate) fn session_failed(error: &beerminal_core::ports::SessionError) -> String {
    use beerminal_core::ports::SessionError;
    match error {
        SessionError::Spawn(reason) => format!("No se pudo abrir la shell: {reason}"),
        SessionError::Closed => "La sesión de esta pestaña ya no responde".to_owned(),
    }
}

pub(crate) fn lines_shown(first: usize, last: usize, total: usize) -> String {
    format!("… líneas {first}–{last} de {total} · ↑↓ para ver el resto")
}

pub(crate) fn diagnosis_failed(error: &beerminal_core::ports::AiError) -> String {
    format!("IA: {error}")
}

pub(crate) fn patch_refused(error: &beerminal_core::diagnosis::PatchError) -> String {
    format!("No se puede aplicar: {error}")
}

pub(crate) fn patch_failed(reason: &str) -> String {
    format!("No se pudo escribir el archivo: {reason}")
}

pub(crate) fn patch_applied(path: &std::path::Path) -> String {
    format!("Cambio aplicado en {} · ⌥⌘Z lo deshace", file_name(path))
}

pub(crate) fn patch_undone(path: &std::path::Path) -> String {
    format!("Cambio deshecho en {}", file_name(path))
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

pub(crate) const MENU_TITLE: &str = "candidatos";
pub(crate) const MENU_HINT: &str = "Tab siguiente · ⇧Tab anterior · Intro aceptar · Esc cancelar";
pub(crate) const SEARCH_TITLE: &str = "Historial:";
pub(crate) const SEARCH_HINT: &str = "↑↓ elegir · Intro usar · ⌘⌫ borrar · Esc salir";

pub(crate) fn history_problem(error: &beerminal_core::ports::HistoryError) -> String {
    format!("Historial no disponible: {}", error.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_message_describes_the_risk() {
        let risk = PasteRisk { lines: 3, has_control_characters: false };
        assert!(paste_confirmation(risk).contains("3 líneas"));
        let hidden = PasteRisk { lines: 1, has_control_characters: true };
        assert!(paste_confirmation(hidden).contains("caracteres de control"));
    }

    #[test]
    fn warnings_are_summarised() {
        assert_eq!(settings_warning(&[]), None);
        let warnings = ["a".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(settings_warning(&warnings).as_deref(), Some("Configuración: a (y 2 más)"));
    }
}

pub(crate) const COMMAND_DONE_TITLE: &str = "Comando terminado";

pub(crate) fn command_failed_title(exit_code: i32) -> String {
    format!("Comando fallido (código {exit_code})")
}

/// A duration as people say it: "12 s", "1 min 15 s", "2 h 3 min".
pub(crate) fn duration_text(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match (seconds / 3600, seconds % 3600 / 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, seconds) => format!("{minutes} min {seconds} s"),
        (hours, minutes, _) => format!("{hours} h {minutes} min"),
    }
}

pub(crate) fn find_bar_text(query: &str, found: bool) -> String {
    let status = if found { "" } else { "  (sin resultados)" };
    format!("Buscar: {query}▏{status}   Intro: anterior · ⇧Intro: siguiente · Esc: cerrar")
}

pub(crate) const PALETTE_SNIPPET: &str = "Snippet:";
pub(crate) const PALETTE_SSH: &str = "Conexión:";
pub(crate) const PALETTE_THEME: &str = "Tema:";

pub(crate) fn palette_title(query: &str) -> String {
    format!("Paleta: {query}▏   ↑↓: elegir · Intro: aceptar · Esc: cerrar")
}

pub(crate) fn snippet_blank_title(blank: &str, input: &str) -> String {
    format!("{blank}: {input}▏   Intro: siguiente · Esc: cancelar")
}

/// The window's own actions, as the palette lists them, each with the
/// shortcut it has now.
pub(crate) fn palette_actions(shortcuts: &Shortcuts) -> Vec<(String, AppCommand)> {
    const ACTIONS: [(&str, AppCommand); 11] = [
        ("Ajustes", AppCommand::Settings),
        ("Nueva pestaña", AppCommand::NewTab),
        ("Pestaña siguiente", AppCommand::NextTab),
        ("Cerrar pestaña o panel", AppCommand::CloseWindow),
        ("Dividir: panel a la derecha", AppCommand::SplitRight),
        ("Dividir: panel debajo", AppCommand::SplitDown),
        ("Panel siguiente", AppCommand::NextPane),
        ("Buscar en la salida", AppCommand::Find),
        ("Explicar el último error con IA", AppCommand::Diagnose),
        ("Deshacer el último cambio de la IA", AppCommand::UndoPatch),
        ("Restablecer el tamaño de letra", AppCommand::ZoomReset),
    ];
    let labelled = |(name, command): (&str, AppCommand)| match shortcuts.label(command) {
        Some(shortcut) => (format!("{name} ({shortcut})"), command),
        None => (name.to_owned(), command),
    };
    ACTIONS.into_iter().map(labelled).collect()
}

#[cfg(test)]
mod duration_tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration_text(Duration::from_secs(12)), "12 s");
        assert_eq!(duration_text(Duration::from_secs(75)), "1 min 15 s");
        assert_eq!(duration_text(Duration::from_secs(7380)), "2 h 3 min");
    }
}

/// Shown under the prompt while the fix for a typo is offered.
pub(crate) fn correction_hint(fixed: &str) -> String {
    format!("¿Querías decir «{fixed}»?   → aceptar · cualquier otra tecla lo descarta")
}
