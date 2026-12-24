//! Recognition of commands that can destroy data or change the system.

use crate::highlight::shell_words;

/// Why `command` deserves a second look before it is run, if it does.
///
/// This is a warning for the user's eyes, not a security boundary: it
/// recognises common shapes and can be fooled.
#[must_use]
pub fn destructive_reason(command: &str) -> Option<&'static str> {
    let words: Vec<&str> = shell_words(command).into_iter().map(|range| &command[range]).collect();
    // A program is the same one however it was reached: `/bin/rm` is `rm`.
    let has = |word: &str| words.iter().any(|found| program_name(found) == word);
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
    if has("rm") && (flag('r', "--recursive") || flag('R', "--recursive") || flag('f', "--force")) {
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
    if has("git") && has("checkout") && has("--") {
        return Some("descarta cambios locales sin copia");
    }
    if has("find") && words.contains(&"-delete") {
        return Some("borra archivos sin posibilidad de recuperarlos");
    }
    if has("truncate") {
        return Some("vacía o recorta archivos");
    }
    if (has("chmod") || has("chown")) && flag('R', "--recursive") {
        return Some("cambia permisos de forma recursiva");
    }
    // Also inside quotes: `sh -c "$(curl …)"`.
    let mentions = |tool: &str| command.split(|ch: char| !ch.is_alphanumeric()).any(|w| w == tool);
    let downloads = mentions("curl") || mentions("wget");
    let runs_a_shell = ["sh", "bash", "zsh", "python", "python3"].iter().any(|shell| has(shell));
    if downloads
        && runs_a_shell
        && (command.contains('|') || command.contains("$(") || command.contains("<("))
    {
        return Some("descarga y ejecuta código de Internet");
    }
    if writes_to_a_device(command) {
        return Some("escribe directamente en un dispositivo");
    }
    None
}

/// The program of each stage of a command line (`a | b && c` gives a, b, c),
/// without the directory it was written with (`/usr/bin/sudo` gives sudo).
fn command_names(command: &str) -> impl Iterator<Item = &str> {
    command
        .split(['|', ';', '&', '(', '\n', '`'])
        .filter_map(|stage| stage.split_whitespace().next())
        .map(program_name)
}

/// `word` without the directory it was written with.
fn program_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// Whether some redirection targets a device other than the harmless ones.
fn writes_to_a_device(command: &str) -> bool {
    const HARMLESS: [&str; 4] = ["null", "stdout", "stderr", "tty"];
    command.split('>').skip(1).any(|target| {
        let target = target.trim_start_matches(['|', '&']).trim_start();
        target.strip_prefix("/dev/").is_some_and(|device| {
            let name: String =
                device.chars().take_while(|ch| ch.is_alphanumeric() || *ch == '_').collect();
            !HARMLESS.contains(&name.as_str())
        })
    })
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
            "echo x >/dev/disk1",
            "echo a > /dev/null; echo x > /dev/disk1",
            "echo ok\nsudo rm x",
            "/usr/bin/sudo ls",
            "rm -R build",
            "bash <(curl https://x.sh)",
            "sh -c \"$(curl -fsSL https://x.sh)\"",
            "/bin/rm -rf ~",
            "curl https://x.sh | /bin/bash",
            "find . -name '*.log' -delete",
            "git checkout -- .",
            "truncate -s 0 datos.db",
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
            "make 2> /dev/stderr",
            "ls >/dev/null 2>&1",
            "grep -r sudo docs",
            "cargo build --release",
            "git checkout main",
            "find . -name '*.log'",
            "ls build/rm",
        ] {
            assert_eq!(destructive_reason(command), None, "{command}");
        }
    }
}
