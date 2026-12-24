//! Tests of `sqlite_history`.

use super::*;

fn host(name: &str) -> HostKey {
    HostKey { user: "ana".to_owned(), host: name.to_owned(), remote: false }
}

fn entry(command: &str, started_at: i64) -> HistoryEntry {
    HistoryEntry {
        command: command.to_owned(),
        cwd: Some("/w".to_owned()),
        exit_code: None,
        started_at,
    }
}

fn commands(store: &SqliteHistory, host: &HostKey) -> Vec<String> {
    store.recent(host, 100).unwrap().into_iter().map(|entry| entry.command).collect()
}

#[test]
fn commands_are_distinct_newest_first_with_latest_data() {
    let mut store = SqliteHistory::in_memory(1000).unwrap();
    let mac = host("mac");
    let first = store.insert(&mac, &entry("make", 10)).unwrap();
    store.insert(&mac, &entry("ls", 20)).unwrap();
    let again = store.insert(&mac, &entry("make", 30)).unwrap();
    store.set_result(first, 1, 5).unwrap();
    store.set_result(again, 0, 7).unwrap();

    let recent = store.recent(&mac, 100).unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].command, "make");
    assert_eq!(recent[0].exit_code, Some(0));
    assert_eq!(recent[0].started_at, 30);
    assert_eq!(recent[1].command, "ls");
    assert_eq!(store.recent(&mac, 1).unwrap().len(), 1);
}

#[test]
fn hosts_do_not_share_history() {
    let mut store = SqliteHistory::in_memory(1000).unwrap();
    store.insert(&host("mac"), &entry("local", 1)).unwrap();
    store.insert(&host("server"), &entry("remote", 2)).unwrap();
    let other_user = HostKey { user: "root".to_owned(), host: "server".to_owned(), remote: false };
    store.insert(&other_user, &entry("as root", 3)).unwrap();
    assert_eq!(commands(&store, &host("mac")), ["local"]);
    assert_eq!(commands(&store, &host("server")), ["remote"]);
    assert_eq!(commands(&store, &other_user), ["as root"]);
}

#[test]
fn a_remote_shell_claiming_a_local_name_has_its_own_history() {
    let mut store = SqliteHistory::in_memory(1000).unwrap();
    let local = host("mac");
    let impostor = HostKey { remote: true, ..host("mac") };
    store.insert(&local, &entry("local command", 1)).unwrap();
    store.insert(&impostor, &entry("remote command", 2)).unwrap();
    assert_eq!(commands(&store, &local), ["local command"]);
    assert_eq!(commands(&store, &impostor), ["remote command"]);
    store.delete_command(&impostor, "local command").unwrap();
    assert_eq!(commands(&store, &local), ["local command"]);
}

#[test]
fn databases_from_before_remote_shells_are_upgraded() {
    let dir = std::env::temp_dir().join(format!("beerminal-migrate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("history.db");
    {
        let old = Connection::open(&path).unwrap();
        old.execute_batch(
                "CREATE TABLE history (id INTEGER PRIMARY KEY, user TEXT NOT NULL, host TEXT NOT NULL,
                     command TEXT NOT NULL, cwd TEXT, exit_code INTEGER, started_at INTEGER NOT NULL,
                     duration_ms INTEGER);
                 CREATE INDEX history_by_host ON history (user, host, id);
                 INSERT INTO history (user, host, command, started_at) VALUES ('ana', 'mac', 'old', 1);",
            )
            .unwrap();
    }
    let mut store = SqliteHistory::open(&path, 1000).unwrap();
    assert_eq!(commands(&store, &host("mac")), ["old"], "old entries are local");
    store.insert(&HostKey { remote: true, ..host("mac") }, &entry("new", 2)).unwrap();
    assert_eq!(commands(&store, &host("mac")), ["old"]);
    drop(store);
    // Opening again must not try to migrate twice.
    assert!(SqliteHistory::open(&path, 1000).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_remote_shells_stored_under_the_names_they_claimed_is_dropped_once() {
    let dir = std::env::temp_dir().join(format!("beerminal-renamed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("history.db");
    let claimed = HostKey { remote: true, ..host("prod-db") };
    {
        // As the previous version left it: no version, remote rows by claimed name.
        let mut store = SqliteHistory::open(&path, 1000).unwrap();
        store.insert(&host("mac"), &entry("local", 1)).unwrap();
        store.insert(&claimed, &entry("claimed", 2)).unwrap();
        store.import(&claimed, &[]).unwrap();
        store.remember("ana@web", true);
        store.connection.execute_batch("PRAGMA user_version = 0;").unwrap();
    }
    let mut store = SqliteHistory::open(&path, 1000).unwrap();
    assert_eq!(commands(&store, &host("mac")), ["local"], "local history is untouched");
    assert!(commands(&store, &claimed).is_empty());
    assert!(!store.was_imported(&claimed).unwrap(), "the server's own is imported again");
    assert_eq!(store.decision("ana@web"), Some(true), "consent is by destination already");

    let typed = HostKey { remote: true, ..host("ana@web") };
    store.insert(&typed, &entry("kept", 3)).unwrap();
    drop(store);
    let store = SqliteHistory::open(&path, 1000).unwrap();
    assert_eq!(commands(&store, &typed), ["kept"], "nothing is dropped a second time");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remote_host_decisions_are_remembered_and_can_change() {
    let mut store = SqliteHistory::in_memory(1000).unwrap();
    assert_eq!(store.decision("web"), None);
    store.remember("web", true);
    store.remember("db", false);
    assert_eq!((store.decision("web"), store.decision("db")), (Some(true), Some(false)));
    store.remember("web", false);
    assert_eq!(store.decision("web"), Some(false));
}

#[test]
fn deleting_removes_every_use_on_that_host_only() {
    let mut store = SqliteHistory::in_memory(1000).unwrap();
    let (mac, server) = (host("mac"), host("server"));
    store.insert(&mac, &entry("secret", 1)).unwrap();
    store.insert(&mac, &entry("secret", 2)).unwrap();
    store.insert(&mac, &entry("keep", 3)).unwrap();
    store.insert(&server, &entry("secret", 4)).unwrap();
    store.delete_command(&mac, "secret").unwrap();
    assert_eq!(commands(&store, &mac), ["keep"]);
    assert_eq!(commands(&store, &server), ["secret"]);
}

#[test]
fn import_is_remembered_per_host() {
    let mut store = SqliteHistory::in_memory(1000).unwrap();
    let mac = host("mac");
    assert!(!store.was_imported(&mac).unwrap());
    store.import(&mac, &[entry("old", 1), entry("older still", 0)]).unwrap();
    assert!(store.was_imported(&mac).unwrap());
    assert!(!store.was_imported(&host("server")).unwrap());
    let remote_mac = HostKey { remote: true, ..mac.clone() };
    assert!(!store.was_imported(&remote_mac).unwrap(), "a remote shell is another history");
    store.import(&remote_mac, &[]).unwrap();
    assert!(store.was_imported(&remote_mac).unwrap());
    assert_eq!(commands(&store, &mac), ["older still", "old"]);
}

#[test]
fn old_entries_are_trimmed() {
    let mut store = SqliteHistory::in_memory(50).unwrap();
    let mac = host("mac");
    for index in 0..(TRIM_INTERVAL * 2) {
        store.insert(&mac, &entry(&format!("cmd {index}"), index as i64)).unwrap();
    }
    let kept = commands(&store, &mac);
    assert!(kept.len() < 50 + TRIM_INTERVAL, "{} entries kept", kept.len());
    assert_eq!(kept[0], format!("cmd {}", TRIM_INTERVAL * 2 - 1));
}

#[test]
fn the_limit_holds_across_short_sessions() {
    let dir = std::env::temp_dir().join(format!("beerminal-trim-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("history.db");
    let mac = host("mac");
    // Many launches, none long enough to reach the trimming interval.
    for session in 0..20 {
        let mut store = SqliteHistory::open(&path, 50).unwrap();
        for index in 0..10 {
            let number = session * 10 + index;
            store.insert(&mac, &entry(&format!("cmd {number}"), i64::from(number))).unwrap();
        }
    }
    let store = SqliteHistory::open(&path, 50).unwrap();
    let kept = commands(&store, &mac);
    assert!(kept.len() < 60, "{} entries kept", kept.len());
    assert_eq!(kept[0], "cmd 199");
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_database_file_is_private_and_persistent() {
    let dir = std::env::temp_dir().join(format!("beerminal-db-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("nested").join("history.db");
    {
        let mut store = SqliteHistory::open(&path, 1000).unwrap();
        store.insert(&host("mac"), &entry("persisted", 1)).unwrap();
    }
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, PRIVATE_FILE);
    let reopened = SqliteHistory::open(&path, 1000).unwrap();
    assert_eq!(commands(&reopened, &host("mac")), ["persisted"]);
    drop(reopened);
    let _ = std::fs::remove_dir_all(&dir);
}
