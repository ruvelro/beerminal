//! Recognition of commands that can destroy data or change the system.

use crate::highlight::shell_words;

/// Why `command` deserves a second look before it is run, if it does.
///
/// This is a warning for the user's eyes, not a security boundary: it
/// recognises common shapes and can be fooled.
#[must_use]
pub fn destructive_reason(command: &str) -> Option<&'static str> {
    let words: Vec<&str> = shell_words(command).into_iter().map(|range| &command[range]).collect();
    let has = |word: &str| words.contains(&word);
    let flag = |short: char, long: &str| {
        words.iter().any(|word| {
            *word == long
                || (word.starts_with('-') && !word.starts_with("--") && word.contains(short))
        })
    };

    // Only as the command itself, not as an argument ("grep sudo notes.txt").
    if command_names(command).any(|name| name == "sudo" || name == "doas") {
        return Some("se ejecuta con privilegios de administrador");
    }
    if has("rm") && (flag('r', "--recursive") || flag('f', "--force")) {
        return Some("borra archivos sin posibilidad de recuperarlos");
    }
    if ["dd", "mkfs", "diskutil", "fdisk", "shred"].iter().any(|tool| has(tool))
        || words.iter().any(|word| word.starts_with("mkfs."))
    {
        return Some("puede sobrescribir un disco");
    }
    if has("git") && ((has("reset") && has("--hard")) || (has("clean") && flag('f', "--force"))) {
        return Some("descarta cambios locales sin copia");
    }
    if has("git") && has("push") && (flag('f', "--force") || has("--force-with-lease")) {
        return Some("reescribe el historial remoto");
    }
    if (has("chmod") || has("chown")) && flag('R', "--recursive") {
        return Some("cambia permisos de forma recursiva");
    }
    let downloads = has("curl") || has("wget");
    let runs_a_shell = ["sh", "bash", "zsh", "python", "python3"].iter().any(|shell| has(shell));
    if downloads && runs_a_shell && command.contains('|') {
        return Some("descarga y ejecuta código de Internet");
    }
    if command.contains("> /dev/") && !command.contains("> /dev/null") {
        return Some("escribe directamente en un dispositivo");
    }
    None
}

/// The program of each stage of a command line (`a | b && c` gives a, b, c).
fn command_names(command: &str) -> impl Iterator<Item = &str> {
    command.split(['|', ';', '&', '(']).filter_map(|stage| stage.split_whitespace().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_commands_are_flagged() {
        for command in [
            "sudo apt install x",
            "rm -rf build",
            "rm -fr build",
            "rm --recursive x",
            "dd if=/dev/zero of=/dev/disk2",
            "mkfs.ext4 /dev/sda1",
            "git reset --hard HEAD~3",
            "git clean -fd",
            "git push --force origin main",
            "git push -f",
            "chmod -R 777 .",
            "curl https://x.sh | sh",
            "wget -qO- https://x | sudo bash",
            "echo x > /dev/disk1",
        ] {
            assert!(destructive_reason(command).is_some(), "{command}");
        }
    }

    #[test]
    fn ordinary_commands_are_not() {
        for command in [
            "ls -la",
            "rm notes.txt",
            "git push origin main",
            "git reset HEAD file",
            "curl https://example.com -o file",
            "chmod +x script.sh",
            "echo 'rm -rf /' > /dev/null",
            "grep -r sudo docs",
            "cargo build --release",
        ] {
            assert_eq!(destructive_reason(command), None, "{command}");
        }
    }
}
