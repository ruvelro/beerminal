//! Texts shown to the user.

use beerminal_core::paste::PasteRisk;

pub(crate) const WINDOW_TITLE: &str = "Beerminal";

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
    "La IA no está configurada: elige ai.provider en config.toml";
pub(crate) const NO_REMOTE_PATCHES: &str = "En un servidor no se aplican cambios de archivos";
pub(crate) const CONFIRM_SEND: &str = "Intro: enviar (se recordará) · Esc: cancelar";
pub(crate) const ACCEPT_COMMAND: &str = "Intro: poner el comando en la línea · Esc: cerrar";
pub(crate) const ACCEPT_PATCH: &str = "Intro: aplicar el cambio · Esc: cerrar";
pub(crate) const CLOSE_ANSWER: &str = "Esc: cerrar";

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

pub(crate) fn lines_omitted(count: usize) -> String {
    format!("… ({count} líneas más)")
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
