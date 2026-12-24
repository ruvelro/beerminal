//! Signing in to the Claude Console with Anthropic's `ant` command.
//!
//! Anthropic offers no sign-in for third-party apps with a claude.ai plan;
//! the Console sign-in of `ant` is the supported way to use the API without
//! pasting a key. Usage is billed to the Console organization. `ant` keeps
//! and renews the tokens itself: Beerminal asks it for an access token for
//! each request and never reads its files.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use beerminal_core::ports::{AiError, UrlOpener};

use super::loopback::SIGN_IN_TIMEOUT;
use super::open_in_browser;

/// Where Homebrew and `go install` put it; a bundled app has no useful `PATH`.
const LOCATIONS: &[&str] = &["/opt/homebrew/bin/ant", "/usr/local/bin/ant"];
/// Variables that would override the Console sign-in.
const OVERRIDES: &[&str] = &["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"];
const POLL: Duration = Duration::from_millis(200);
const MAX_TOKEN_LEN: usize = 8 * 1024;
/// How long `ant` may take to print (and renew, if needed) the access token.
const TOKEN_TIMEOUT: Duration = Duration::from_secs(30);

/// How a compiled program starts on macOS: one architecture or several.
const BINARY_MAGICS: &[[u8; 4]] =
    &[[0xcf, 0xfa, 0xed, 0xfe], [0xce, 0xfa, 0xed, 0xfe], [0xca, 0xfe, 0xba, 0xbe]];

/// The `ant` program, if it is installed.
pub(crate) fn program(home: Option<&Path>) -> Option<PathBuf> {
    let go_bin = home.map(|home| home.join("go").join("bin").join("ant"));
    LOCATIONS.iter().map(PathBuf::from).chain(go_bin).find(|path| is_compiled_program(path))
}

/// Whether `path` is a compiled program. Apache Ant, the build tool, is
/// also called `ant` and installed in the same places, but it is a shell
/// script: running it with our arguments would start a build.
fn is_compiled_program(path: &Path) -> bool {
    let mut start = [0; 4];
    let read = std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok() && BINARY_MAGICS.contains(&start)
}

/// Whether `ant` has a saved sign-in. Only the file's presence is checked.
pub(crate) fn has_sign_in(home: Option<&Path>) -> bool {
    let directory = std::env::var_os("ANTHROPIC_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".config").join("anthropic")));
    directory.is_some_and(|directory| directory.join("credentials").is_dir())
}

/// A current access token of the Console sign-in, renewed by `ant` if needed.
pub(crate) fn access_token(program: &Path) -> Result<String, AiError> {
    let mut child = command(program)
        .args(["auth", "print-credentials", "--access-token"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| AiError::NotConfigured(format!("no se pudo ejecutar ant: {error}")))?;
    // Renewing the session talks to the network: it may not hang the request.
    let succeeded = wait(&mut child, TOKEN_TIMEOUT) == Some(true);
    let mut printed = Vec::new();
    if let Some(output) = child.stdout.take() {
        // A token fits in the pipe, so nothing was waiting to be read.
        let _ = output.take(MAX_TOKEN_LEN as u64 + 1).read_to_end(&mut printed);
    }
    let token = String::from_utf8_lossy(&printed).trim().to_owned();
    let usable = !token.is_empty()
        && token.len() <= MAX_TOKEN_LEN
        && token.bytes().all(|byte| byte.is_ascii_graphic());
    if succeeded && usable {
        return Ok(token);
    }
    Err(AiError::NotConfigured(
        "la sesión de Console ha caducado o no existe: inicia sesión en Ajustes (⌘,)".to_owned(),
    ))
}

/// Runs `ant auth login`, opening its page in the browser ourselves and
/// letting it receive the answer on a local port, so nothing is pasted.
pub(crate) fn login(
    program: &Path,
    opener: Arc<dyn UrlOpener + Send + Sync>,
) -> Result<String, AiError> {
    let port = free_port()?;
    let mut child = command(program)
        .args(["auth", "login", "--no-browser", "--callback-port", &port.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| AiError::NotConfigured(format!("no se pudo ejecutar ant: {error}")))?;
    let opened = Arc::new(AtomicBool::new(false));
    let readers: Vec<_> = [
        child.stdout.take().map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        child.stderr.take().map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|pipe| {
        let opener = Arc::clone(&opener);
        let opened = Arc::clone(&opened);
        std::thread::spawn(move || watch_output(pipe, opener.as_ref(), &opened))
    })
    .collect();
    let finished = wait(&mut child, SIGN_IN_TIMEOUT);
    let last_lines: Vec<String> =
        readers.into_iter().filter_map(|reader| reader.join().ok()).flatten().collect();
    match finished {
        Some(true) => Ok("Sesión de Console iniciada con ant".to_owned()),
        Some(false) => Err(AiError::NotConfigured(format!(
            "ant no pudo iniciar sesión: {}",
            last_lines.last().map_or("sin detalles", String::as_str)
        ))),
        None => {
            Err(AiError::NotConfigured("no se terminó el inicio de sesión a tiempo".to_owned()))
        }
    }
}

fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    for variable in OVERRIDES {
        command.env_remove(variable);
    }
    command
}

/// Reads `ant`'s output, opens the first sign-in page it prints, and
/// returns its last line, to explain a failure.
fn watch_output(
    pipe: Box<dyn Read + Send>,
    opener: &dyn UrlOpener,
    opened: &AtomicBool,
) -> Option<String> {
    let mut last = None;
    for line in BufReader::new(pipe).lines().map_while(Result::ok) {
        let page = line.split_whitespace().find(|word| word.starts_with("https://"));
        if let Some(page) = page {
            if !opened.swap(true, Ordering::SeqCst) {
                let _ = open_in_browser(opener, page);
            }
        }
        if !line.trim().is_empty() {
            last = Some(line.trim().to_owned());
        }
    }
    last
}

/// Waits for `child`; `None` if it had to be stopped.
fn wait(child: &mut Child, timeout: Duration) -> Option<bool> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) => std::thread::sleep(POLL),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

fn free_port() -> Result<u16, AiError> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|error| AiError::Network(error.to_string()))?;
    let port = listener.local_addr().map_err(|error| AiError::Network(error.to_string()))?.port();
    Ok(port)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn script(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("ant");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("beerminal-ant-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_script_called_ant_is_not_taken_for_the_program() {
        let dir = temp_dir("kind");
        let apache = script(&dir, "echo 'Buildfile: build.xml does not exist!'; exit 1");
        assert!(!is_compiled_program(&apache), "Apache Ant starts with a shell script");
        assert!(!is_compiled_program(&dir.join("missing")));
        assert!(is_compiled_program(Path::new("/bin/ls")));
    }

    #[test]
    fn the_token_is_what_ant_prints() {
        let dir = temp_dir("token");
        let ant =
            script(&dir, "[ \"$*\" = 'auth print-credentials --access-token' ] && echo tok-123");
        assert_eq!(access_token(&ant).unwrap(), "tok-123");
        let failing = script(&dir, "echo 'not logged in' >&2; exit 1");
        assert!(matches!(access_token(&failing), Err(AiError::NotConfigured(_))));
    }

    struct Recorder(std::sync::Mutex<Vec<String>>);

    impl UrlOpener for Recorder {
        fn open(&self, url: &beerminal_core::links::SafeUrl) {
            self.0.lock().unwrap().push(url.as_str().to_owned());
        }
    }

    #[test]
    fn login_opens_the_page_ant_prints() {
        let dir = temp_dir("login");
        let ant =
            script(&dir, "echo 'Open https://platform.claude.com/oauth?x=1 to sign in'; sleep 0.3");
        let recorder = Arc::new(Recorder(std::sync::Mutex::new(Vec::new())));
        login(&ant, recorder.clone()).unwrap();
        assert_eq!(*recorder.0.lock().unwrap(), vec!["https://platform.claude.com/oauth?x=1"]);
    }
}
