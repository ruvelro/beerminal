//! Texts of the settings panel.

use beerminal_core::config::{AiProviderKind, ConfigValue};

pub(super) const TITLE: &str = "Ajustes   ↑↓: elegir · Intro: cambiar · Esc: cerrar";
pub(super) const EDIT_HINT: &str = "Intro: guardar · Esc: cancelar";
pub(super) const OPTIONAL_HINT: &str = "Intro: guardar · vacío: valor por defecto · Esc: cancelar";
pub(super) const KEY_HINT: &str =
    "Pega o escribe la clave · Intro: guardarla en el llavero de macOS · Esc: cancelar";
pub(super) const THEME_HINT: &str =
    "Incluidos: beerminal-dark, beerminal-light, dracula, solarized-dark, o uno de tu carpeta themes";
pub(super) const SAVED: &str = "Guardado en config.toml";
pub(super) const KEY_SAVED: &str = "Clave guardada en el llavero de macOS";
pub(super) const SAVING_KEY: &str =
    "Guardando la clave en el llavero… si macOS pide permiso, contesta en su ventana";
pub(super) const KEY_NOT_NEEDED: &str =
    "Este proveedor no usa clave: elige antes anthropic, openai u openrouter";
pub(super) const NO_SIGN_IN: &str =
    "Este proveedor no tiene inicio de sesión: elige anthropic, openrouter o chatgpt";
pub(super) const SIGNING_IN: &str =
    "Abriendo el navegador… termina allí; Beerminal espera hasta 5 minutos";
pub(super) const SIGNING_OUT: &str = "Cerrando la sesión…";
pub(super) const ALREADY_SIGNING_IN: &str = "Ya hay un inicio de sesión en curso";
pub(super) const ACCOUNT_LABEL: &str = "IA: cuenta";
pub(super) const ACCOUNT_HINT: &str = "Intro: iniciar sesión en el navegador · ⌫: cerrar sesión";
pub(super) const NO_ACCOUNT: &str = "no disponible con este proveedor";
pub(super) const NOT_A_NUMBER: &str = "Escribe un número";
pub(super) const EMPTY: &str = "No puede quedar vacío";
pub(super) const API_KEY_LABEL: &str = "IA: clave de la API";
pub(super) const DEFAULT_VALUE: &str = "(por defecto)";

/// What a setting is called in the panel.
pub(super) fn label(key: &str) -> &'static str {
    match key {
        "font.family" => "Fuente: familia",
        "font.size" => "Fuente: tamaño",
        "window.padding" => "Ventana: margen",
        "theme.name" => "Tema",
        "theme.follow_system" => "Tema: seguir el modo claro u oscuro de macOS",
        "theme.dark" => "Tema: en modo oscuro",
        "theme.light" => "Tema: en modo claro",
        "scrollback.lines" => "Historial de pantalla: líneas",
        "blocks.spacing" => "Comandos: líneas en blanco entre bloques",
        "paste.confirm" => "Pegado: confirmar si es arriesgado",
        "bell.sound" => "Campana: sonido",
        "tabs.always_show_bar" => "Pestañas: mostrar siempre la barra",
        "status_bar.show" => "Barra inferior: IA, atajos y último comando",
        "session.restore" => "Sesión: reabrir las pestañas al iniciar",
        "notify.after_seconds" => "Avisos: duración mínima del comando (s)",
        "shell.program" => "Shell: programa",
        "shell.integration" => "Shell: integración (bloques y códigos)",
        "editor.enabled" => "Editor de línea de Beerminal",
        "history.redact" => "Historial: ocultar secretos",
        "history.entries" => "Historial: comandos guardados por servidor",
        "ssh.integration" => "SSH: integrar la shell de los servidores",
        "ai.provider" => "IA: proveedor",
        "ai.model" => "IA: modelo",
        "ai.endpoint" => "IA: dirección del servicio",
        "ai.automatic" => "IA: explicar cada fallo sin preguntar",
        _ => "",
    }
}

/// A value as the panel shows it.
pub(super) fn shown(value: &ConfigValue) -> String {
    match value {
        ConfigValue::Flag(true) => "sí".to_owned(),
        ConfigValue::Flag(false) => "no".to_owned(),
        ConfigValue::Number(number) => number.to_string(),
        ConfigValue::Text(text) if text.is_empty() => DEFAULT_VALUE.to_owned(),
        ConfigValue::Text(text) => text.clone(),
    }
}

/// What the row of the API key says about it.
pub(super) fn key_status(provider: AiProviderKind, stored: bool) -> &'static str {
    match (provider.key_account(), stored) {
        (None, _) if provider == AiProviderKind::ChatGpt => "no hace falta: inicia sesión",
        (None, _) => "no hace falta",
        (Some(_), true) => "guardada en el llavero",
        (Some(_), false) => "sin clave",
    }
}

pub(super) fn invalid_value(error: &beerminal_core::config::ConfigError) -> String {
    format!("Valor no válido: {error}")
}

pub(super) fn save_failed(reason: &str) -> String {
    format!("No se pudo guardar: {reason}")
}
