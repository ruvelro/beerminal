//! Texts of the status bar at the bottom of the window.

use std::time::Duration;

use beerminal_core::keys::AppCommand;

pub(super) const AI_OFF: &str = "IA desactivada · configurar";
pub(super) const RUNNING: &str = "⏵ ejecutando";

/// The shortcuts shown as buttons, in order; the last ones give way
/// first when the window is narrow. The assistant has its own piece.
pub(super) const SHORTCUTS: [(AppCommand, &str); 4] = [
    (AppCommand::Palette, "⌘P paleta"),
    (AppCommand::Settings, "⌘, ajustes"),
    (AppCommand::Find, "⌘F buscar"),
    (AppCommand::NewTab, "⌘T pestaña"),
];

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

/// Where the shell is: the directory with `~` for the home, preceded by
/// the server for a remote shell.
pub(super) fn place(cwd: &str, home: Option<&str>, server: Option<&str>) -> String {
    let shortened = match home.filter(|home| !home.is_empty() && *home != "/") {
        Some(home) if cwd == home => "~".to_owned(),
        Some(home) => cwd
            .strip_prefix(home)
            .filter(|rest| rest.starts_with('/'))
            .map_or_else(|| cwd.to_owned(), |rest| format!("~{rest}")),
        None => cwd.to_owned(),
    };
    match server {
        Some(server) => format!("{server}:{shortened}"),
        None => shortened,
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
    fn places_use_the_home_and_name_the_server() {
        let home = Some("/Users/ana");
        assert_eq!(place("/Users/ana", home, None), "~");
        assert_eq!(place("/Users/ana/src/beerminal", home, None), "~/src/beerminal");
        assert_eq!(place("/Users/anabel", home, None), "/Users/anabel");
        assert_eq!(place("/etc", None, None), "/etc");
        assert_eq!(place("/home/deploy/app", Some("/home/deploy"), Some("web1")), "web1:~/app");
    }
}
