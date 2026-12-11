//! The user's folder of themes: what is in it, and adding a color scheme
//! written for Beerminal, Alacritty or iTerm2 to it.

use std::fs;
use std::path::Path;

use beerminal_core::theme::{ThemeName, BUILTIN_THEME_NAMES};

use crate::atomic_write::{write_atomically, Access};
use crate::text_file::{read_text_file, TextFile};
use crate::theme_file::{load_theme, theme_in};

/// The kinds of file a theme comes in.
const EXTENSIONS: [&str; 2] = ["toml", "itermcolors"];
/// Themes listed at most; a folder with more is not looked at further.
const MAX_THEMES: usize = 200;

/// Whether `file` is of a kind that may hold a theme.
pub(crate) fn may_be_theme(file: &Path) -> bool {
    extension_of(file).is_some()
}

fn extension_of(file: &Path) -> Option<&'static str> {
    let extension = file.extension()?.to_str()?.to_ascii_lowercase();
    EXTENSIONS.into_iter().find(|known| *known == extension)
}

/// Every theme that can be chosen: the user's that load, then the built-in
/// ones they do not replace.
pub(crate) fn theme_names(themes_dir: &Path) -> Vec<ThemeName> {
    let entries = fs::read_dir(themes_dir).into_iter().flatten().flatten().take(MAX_THEMES);
    let mut names: Vec<ThemeName> = entries
        .filter_map(|entry| {
            let path = entry.path();
            extension_of(&path)?;
            ThemeName::parse(path.file_stem()?.to_str()?)
        })
        .filter(|name| load_theme(themes_dir, name).is_ok())
        .collect();
    names.sort_by(|one, other| one.as_str().cmp(other.as_str()));
    names.dedup();
    let builtin = BUILTIN_THEME_NAMES.iter().filter_map(|name| ThemeName::parse(name));
    for name in builtin {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Copies the color scheme in `file` to the folder of themes, under a name
/// made from the file's, and returns that name. Nothing is copied unless
/// it is a theme that can be used, and a theme of the user's is never
/// replaced by a different one.
pub(crate) fn import_theme(themes_dir: &Path, file: &Path) -> Result<ThemeName, String> {
    let extension =
        extension_of(file).ok_or("no es un tema: se espera un .toml o un .itermcolors")?;
    let stem = file.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
    let name = name_from(stem).ok_or("el nombre del archivo no sirve como nombre de tema")?;
    let content = match read_text_file(file) {
        TextFile::Content(content) => content,
        TextFile::Missing => return Err("el archivo ya no está".to_owned()),
        TextFile::Unreadable(reason) => return Err(reason),
    };
    theme_in(&content, extension, &name)
        .map_err(|reason| format!("no es un tema válido: {reason}"))?;

    let target = themes_dir.join(format!("{}.{extension}", name.as_str()));
    let taken = EXTENSIONS.iter().any(|other| {
        let existing = themes_dir.join(format!("{}.{other}", name.as_str()));
        match read_text_file(&existing) {
            TextFile::Missing => false,
            TextFile::Content(text) => existing != target || text != content,
            TextFile::Unreadable(_) => true,
        }
    });
    if taken {
        return Err(format!("ya tienes otro tema llamado «{}»", name.as_str()));
    }
    fs::create_dir_all(themes_dir).map_err(|error| error.to_string())?;
    write_atomically(&target, content.as_bytes(), Access::AsBefore)
        .map_err(|error| error.to_string())?;
    Ok(name)
}

/// A theme name out of a file name: `Solarized Dark` gives `solarized-dark`.
fn name_from(stem: &str) -> Option<ThemeName> {
    let mut name = String::new();
    for ch in stem.chars().flat_map(char::to_lowercase) {
        let kept = ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_';
        if kept {
            name.push(ch);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    let name: String = name.trim_end_matches('-').chars().take(64).collect();
    ThemeName::parse(name.trim_end_matches('-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "foreground = \"#d8dce4\"\nbackground = \"#16181d\"\ncursor = \"#f2b134\"\n\
        selection = \"#33415a\"\nansi = [\"#000000\", \"#ff0000\", \"#00ff00\", \"#ffff00\", \
        \"#0000ff\", \"#ff00ff\", \"#00ffff\", \"#ffffff\", \"#000000\", \"#ff0000\", \"#00ff00\", \
        \"#ffff00\", \"#0000ff\", \"#ff00ff\", \"#00ffff\", \"#ffffff\"]\n";

    fn scratch(label: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("beerminal-themes-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("downloads")).unwrap();
        dir
    }

    #[test]
    fn names_are_made_from_file_names() {
        let name = |stem| name_from(stem).map(|name| name.as_str().to_owned());
        assert_eq!(name("Solarized Dark").as_deref(), Some("solarized-dark"));
        assert_eq!(name("Tomorrow Night (Eighties)").as_deref(), Some("tomorrow-night-eighties"));
        assert_eq!(name("nord_2").as_deref(), Some("nord_2"));
        assert_eq!(name("../../etc"), Some("etc".to_owned()));
        assert_eq!(name("···"), None);
    }

    #[test]
    fn a_theme_is_copied_once_checked_and_then_listed() {
        let dir = scratch("import");
        let themes = dir.join("themes");
        let file = dir.join("downloads").join("Mi Tema.toml");
        fs::write(&file, OWN).unwrap();

        let name = import_theme(&themes, &file).unwrap();
        assert_eq!(name.as_str(), "mi-tema");
        assert_eq!(fs::read_to_string(themes.join("mi-tema.toml")).unwrap(), OWN);
        // Again, the same: nothing to complain about.
        assert_eq!(
            import_theme(&themes, &file).map(|name| name.as_str().to_owned()).as_deref(),
            Ok("mi-tema")
        );

        let names: Vec<String> =
            theme_names(&themes).iter().map(|name| name.as_str().to_owned()).collect();
        assert_eq!(names[0], "mi-tema");
        assert!(names.contains(&"dracula".to_owned()) && names.len() == 5, "{names:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_not_a_theme_or_would_replace_one_is_refused() {
        let dir = scratch("refuse");
        let themes = dir.join("themes");
        let downloads = dir.join("downloads");

        fs::write(downloads.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        assert!(import_theme(&themes, &downloads.join("Cargo.toml"))
            .unwrap_err()
            .contains("válido"));
        fs::write(downloads.join("notas.txt"), OWN).unwrap();
        assert!(import_theme(&themes, &downloads.join("notas.txt")).is_err());
        assert!(!themes.exists(), "nothing was written");

        fs::write(downloads.join("mio.toml"), OWN).unwrap();
        import_theme(&themes, &downloads.join("mio.toml")).unwrap();
        fs::write(downloads.join("mio.toml"), OWN.replace("#d8dce4", "#ffffff")).unwrap();
        let refused = import_theme(&themes, &downloads.join("mio.toml")).unwrap_err();
        assert!(refused.contains("ya tienes"), "{refused}");
        assert_eq!(fs::read_to_string(themes.join("mio.toml")).unwrap(), OWN, "untouched");
        let _ = fs::remove_dir_all(&dir);
    }
}
