//! Texts of the status bar at the bottom of the window.

use std::time::Duration;

use beerminal_core::keys::{AppCommand, Shortcuts};

pub(super) const AI_OFF: &str = "IA desactivada · configurar";
pub(super) const AUTOMATIC_ON: &str = "auto: sí";
pub(super) const AUTOMATIC_OFF: &str = "auto: no";

/// The shortcuts shown as buttons, in order; the last ones give way
/// first when the window is narrow. The assistant has its own piece.
pub(super) const SHORTCUTS: [(AppCommand, &str); 4] = [
    (AppCommand::Palette, "paleta"),
    (AppCommand::Settings, "ajustes"),
    (AppCommand::Find, "buscar"),
    (AppCommand::NewTab, "pestaña"),
];

/// A button of the bar: the shortcut it has now and what it does.
pub(super) fn shortcut(shortcuts: &Shortcuts, command: AppCommand, name: &str) -> String {
    match shortcuts.label(command) {
        Some(keys) => format!("{keys} {name}"),
        None => name.to_owned(),
    }
}

pub(super) fn ai_idle(label: &str) -> String {
    format!("✦ {label}")
}

pub(super) fn ai_offered(label: &str) -> String {
    format!("✦ {label} · ⌘I: ¿por qué falló?")
}

pub(super) fn ai_confirming(label: &str) -> String {
    format!("✦ {label} · ¿enviar?")
}

pub(super) fn ai_waiting(label: &str, waited: Duration) -> String {
    format!("✦ {label} · pensando {} s", waited.as_secs())
}

pub(super) fn ai_answered(label: &str) -> String {
    format!("✦ {label} · respuesta lista")
}

/// A command still running, and for how long, in whole seconds so that
/// the count does not flicker.
pub(super) fn running(took: Duration) -> String {
    let whole = Duration::from_secs(took.as_secs());
    let shown =
        if whole.as_secs() < 10 { format!("{} s", whole.as_secs()) } else { duration(whole) };
    format!("● ejecutando {shown}")
}

/// The server a remote shell runs on.
pub(super) fn remote(server: &str) -> String {
    format!("SSH {server}")
}

/// The result of the last command: a mark, the exit code if it failed, and
/// how long it took.
pub(super) fn last_result(exit_code: i32, took: Duration) -> String {
    let took = duration(took);
    match exit_code {
        0 => format!("✓ {took}"),
        code => format!("✗ {code} · {took}"),
    }
}

/// A duration as people say it: tenths under ten seconds, then seconds,
/// then minutes.
pub(super) fn duration(took: Duration) -> String {
    let seconds = took.as_secs_f64();
    if seconds < 10.0 {
        format!("{seconds:.1} s").replace('.', ",")
    } else if seconds < 60.0 {
        format!("{} s", took.as_secs())
    } else if seconds < 3600.0 {
        format!("{} min {} s", took.as_secs() / 60, took.as_secs() % 60)
    } else {
        format!("{} h {} min", took.as_secs() / 3600, took.as_secs() % 3600 / 60)
    }
}

pub(super) fn branch(name: &str) -> String {
    format!("⎇ {name}")
}

/// Where the shell is: the directory, with `~` for the home.
pub(super) fn place(cwd: &str, home: Option<&str>) -> String {
    match home.filter(|home| !home.is_empty() && *home != "/") {
        Some(home) if cwd == home => "~".to_owned(),
        Some(home) => cwd
            .strip_prefix(home)
            .filter(|rest| rest.starts_with('/'))
            .map_or_else(|| cwd.to_owned(), |rest| format!("~{rest}")),
        None => cwd.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration(Duration::from_millis(340)), "0,3 s");
        assert_eq!(duration(Duration::from_millis(12_700)), "12 s");
        assert_eq!(duration(Duration::from_secs(185)), "3 min 5 s");
        assert_eq!(duration(Duration::from_secs(7_260)), "2 h 1 min");
    }

    #[test]
    fn results_say_whether_it_worked() {
        assert_eq!(last_result(0, Duration::from_millis(300)), "✓ 0,3 s");
        assert_eq!(last_result(127, Duration::from_secs(2)), "✗ 127 · 2,0 s");
    }

    #[test]
    fn places_use_the_home() {
        let home = Some("/Users/ana");
        assert_eq!(place("/Users/ana", home), "~");
        assert_eq!(place("/Users/ana/src/beerminal", home), "~/src/beerminal");
        assert_eq!(place("/Users/anabel", home), "/Users/anabel");
        assert_eq!(place("/etc", None), "/etc");
    }

    #[test]
    fn a_running_command_counts_whole_seconds() {
        assert_eq!(running(Duration::from_millis(2_900)), "● ejecutando 2 s");
        assert_eq!(running(Duration::from_millis(75_400)), "● ejecutando 1 min 15 s");
    }
}
