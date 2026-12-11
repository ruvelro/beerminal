//! Tests of `followup`.

use super::*;

fn after(line: &str) -> Option<String> {
    follow_up(line, 0)
}

#[test]
fn going_into_a_new_directory_is_offered() {
    assert_eq!(after("mkdir fotos").as_deref(), Some("cd fotos"));
    assert_eq!(after("  mkdir -p a/b/c ").as_deref(), Some("cd a/b/c"));
    assert_eq!(after("mkdir -m 755 web").as_deref(), Some("cd web"));
    assert_eq!(after("mkdir -pm 755 web").as_deref(), Some("cd web"));
    assert_eq!(after("mkdir -- web").as_deref(), Some("cd web"));
    assert_eq!(after("sudo mkdir /srv/datos").as_deref(), Some("cd /srv/datos"));
    assert_eq!(after("mkdir ~/proyectos/nuevo").as_deref(), Some("cd ~/proyectos/nuevo"));
    assert_eq!(after("cargo new --lib motor").as_deref(), Some("cd motor"));
    assert_eq!(after("git init web").as_deref(), Some("cd web"));
}

#[test]
fn the_name_is_repeated_as_it_was_typed() {
    assert_eq!(after("mkdir 'mis fotos'").as_deref(), Some("cd 'mis fotos'"));
    assert_eq!(after(r#"mkdir "mis fotos""#).as_deref(), Some(r#"cd "mis fotos""#));
    assert_eq!(after(r"mkdir mis\ fotos").as_deref(), Some(r"cd mis\ fotos"));
    assert_eq!(after("mkdir 'a;b'").as_deref(), Some("cd 'a;b'"));
}

#[test]
fn a_cloned_repository_is_entered_by_the_name_git_gave_it() {
    let cd = |line: &str| after(line);
    assert_eq!(cd("git clone https://github.com/a/beerminal.git").as_deref(), Some("cd beerminal"));
    assert_eq!(cd("git clone https://github.com/a/beerminal/").as_deref(), Some("cd beerminal"));
    assert_eq!(cd("git clone git@github.com:a/b.c.git").as_deref(), Some("cd b.c"));
    assert_eq!(cd("git clone host:repo").as_deref(), Some("cd repo"));
    assert_eq!(cd("git clone --depth 1 -b main https://x/y z").as_deref(), Some("cd z"));
    assert_eq!(cd("git clone https://x/y 'mi copia'").as_deref(), Some("cd 'mi copia'"));
    assert_eq!(cd("git clone --bare https://x/y"), None, "the directory has another name");
    assert_eq!(cd("git clone 'https://x/y z'"), None, "not a plain name");
    assert_eq!(cd("git clone https://x/.git"), None);
    assert_eq!(cd("git clone"), None);
}

#[test]
fn the_usual_next_step_is_offered() {
    assert_eq!(after("git add .").as_deref(), Some("git commit"));
    assert_eq!(after("git add -p src/a.rs").as_deref(), Some("git commit"));
    assert_eq!(after("git commit -m 'Arreglo'").as_deref(), Some("git push"));
    assert_eq!(after("git commit").as_deref(), Some("git push"));
    assert_eq!(after("python3 -m venv .venv").as_deref(), Some("source .venv/bin/activate"));
    assert_eq!(after("chmod +x instalar.sh").as_deref(), Some("./instalar.sh"));
    assert_eq!(after("chmod 755 'mi script'").as_deref(), Some("./'mi script'"));
    assert_eq!(after("chmod u+x bin/correr").as_deref(), Some("bin/correr"));
    assert_eq!(after("chmod +x ~/bin/correr").as_deref(), Some("~/bin/correr"));
}

#[test]
fn nothing_is_offered_when_the_next_step_is_not_clear() {
    assert_eq!(follow_up("mkdir fotos", 1), None, "it failed");
    assert_eq!(after("mkdir a b"), None, "which one?");
    assert_eq!(after("mkdir"), None);
    assert_eq!(after("mkdir -p"), None);
    assert_eq!(after("mkdir -m"), None);
    assert_eq!(after("ls fotos"), None);
    assert_eq!(after("mkdir -- -raro"), None, "cd would take it for an option");
    assert_eq!(after("git add"), None, "nothing was staged");
    assert_eq!(after("git commit --amend"), None, "pushing it would be refused");
    assert_eq!(after("git init"), None, "already there");
    assert_eq!(after("git -C otro add ."), None);
    assert_eq!(after("chmod 644 notas.txt"), None);
    assert_eq!(after("chmod +x a b"), None);
    assert_eq!(after("python3 -m venv"), None);
}

#[test]
fn lines_that_are_more_than_one_plain_command_are_left_alone() {
    for line in [
        "mkdir a && cd a",
        "mkdir a; ls",
        "mkdir {a,b}",
        "mkdir $(date +%s)",
        "mkdir \"$nombre\"",
        "mkdir `date`",
        "mkdir a > /dev/null",
        "mkdir 'sin cerrar",
        "mkdir a\\",
        "mkdir a\nls",
        "git add . && git commit",
    ] {
        assert_eq!(after(line), None, "{line}");
    }
}
