//! Texts of the settings panel.

use beerminal_core::config::{AiProviderKind, ConfigValue};

pub(super) const TITLE: &str =
    "Ajustes   ↑↓: elegir · Tab: otra sección · Intro: cambiar · Esc: cerrar";
pub(super) const EDIT_HINT: &str = "Intro: guardar · Esc: cancelar";
pub(super) const OPTIONAL_HINT: &str = "Intro: guardar · vacío: valor por defecto · Esc: cancelar";
pub(super) const KEY_HINT: &str =
    "Pega o escribe la clave · Intro: guardarla en el llavero de macOS · Esc: cancelar";
pub(super) const THEME_HINT: &str =
    "Incluidos: beerminal-dark, beerminal-light, dracula, solarized-dark, o uno de tu carpeta themes";
pub(super) const MODULES_HINT: &str =
    "Nombres de módulos de Starship, con comas: gcloud, aws, kubernetes, nodejs, python, docker_context…";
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
pub(super) const ACCOUNT_LABEL: &str = "Cuenta";
pub(super) const ACCOUNT_HINT: &str = "Intro: iniciar sesión en el navegador · ⌫: cerrar sesión";
pub(super) const NO_ACCOUNT: &str = "no disponible con este proveedor";
pub(super) const NOT_A_NUMBER: &str = "Escribe un número";
pub(super) const EMPTY: &str = "No puede quedar vacío";
pub(super) const API_KEY_LABEL: &str = "Clave de la API";
pub(super) const DEFAULT_VALUE: &str = "(por defecto)";
pub(super) const NO_MODULES: &str = "(ninguno)";

pub(super) const AI_SECTION: &str = "Inteligencia artificial";

pub(super) fn theme_imported(name: &str) -> String {
    format!("Tema «{name}» importado y en uso; está en tu carpeta themes")
}

pub(super) fn theme_refused(reason: &str) -> String {
    format!("No se ha importado el tema: {reason}")
}

/// The section of the panel a setting is listed under.
pub(super) fn section(key: &str) -> &'static str {
    match key.split('.').next().unwrap_or_default() {
        "font" | "blocks" => "Texto y espaciado",
        "window" | "theme" => "Aspecto",
        "tabs" | "status_bar" | "session" | "scrollback" => "Ventana y pestañas",
        "bell" | "notify" | "paste" | "updates" => "Avisos y seguridad",
        "shell" | "editor" | "prompt" | "ssh" => "Shell",
        "history" => "Historial de comandos",
        _ => AI_SECTION,
    }
}

/// What a setting is called in the panel, under its section.
pub(super) fn label(key: &str) -> &'static str {
    match key {
        "font.family" => "Fuente",
        "font.size" => "Tamaño de la letra",
        "font.line_height" => "Altura de línea (1 a 2 veces la letra)",
        "blocks.lines_before_output" => "Líneas en blanco antes de la respuesta",
        "blocks.lines_after_output" => "Líneas en blanco después de la respuesta",
        "window.padding" => "Margen de la ventana",
        "theme.name" => "Tema",
        "theme.follow_system" => "Seguir el modo claro u oscuro de macOS",
        "theme.dark" => "Tema en modo oscuro",
        "theme.light" => "Tema en modo claro",
        "scrollback.lines" => "Líneas de pantalla que se conservan",
        "paste.confirm" => "Confirmar un pegado arriesgado",
        "bell.sound" => "Sonido de la campana",
        "tabs.always_show_bar" => "Mostrar siempre la barra de pestañas",
        "status_bar.show" => "Barra inferior: IA, atajos y último comando",
        "session.restore" => "Reabrir las pestañas al iniciar",
        "notify.after_seconds" => "Avisar si un comando dura más de (s)",
        "shell.program" => "Programa",
        "shell.integration" => "Integración (bloques y códigos)",
        "editor.enabled" => "Editor de línea de Beerminal",
        "prompt.hide_modules" => "Módulos de Starship ocultos en el prompt",
        "updates.check" => "Buscar versiones nuevas al abrir (GitHub)",
        "history.redact" => "Ocultar secretos",
        "history.entries" => "Comandos guardados por servidor",
        "ssh.integration" => "Integrar la shell de los servidores (SSH)",
        "ai.provider" => "Proveedor",
        "ai.model" => "Modelo",
        "ai.endpoint" => "Dirección del servicio",
        "ai.automatic" => "Explicar cada fallo sin preguntar",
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
