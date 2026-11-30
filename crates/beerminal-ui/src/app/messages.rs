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
