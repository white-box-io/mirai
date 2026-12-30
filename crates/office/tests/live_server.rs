//! Checks against a real server and a real database. Ignored by default: they need Mirai's saved connectors.
//!
//! Upload: `MIRAI_TEST_CONNECTOR` = connector id, `MIRAI_TEST_REMOTE_ROOT` = a throwaway folder whose name contains
//! "mirai_upload_test". Before the run it holds `old/page.php` and `index.php`; the folder itself belongs to an
//! unknown user, its parent to the site's user (`MIRAI_TEST_OWNER`, "user:group").
//! Table copy: `MIRAI_TEST_LIVE`, `MIRAI_TEST_LIVE_DB`, `MIRAI_TEST_TABLE`, `MIRAI_TEST_LOCAL` (connection names).
//! Run: `cargo test -p office --test live_server -- --ignored --nocapture`

use office::{Connection, remote};
use std::path::Path;

const LOCAL_TEST_DATABASE: &str = "mirai_pull_test";

fn setting(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

fn write_local(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn test_connection(local_root: &Path) -> Connection {
    let connector_id = setting("MIRAI_TEST_CONNECTOR");
    let connector = office::connection::connectors().into_iter().find(|connector| connector.id == connector_id).expect("connector");
    let remote_root = setting("MIRAI_TEST_REMOTE_ROOT");
    assert!(remote_root.contains("mirai_upload_test"), "refusing to test in {remote_root}");
    Connection {
        name: "mirai-upload-test".into(),
        local_root: local_root.to_string_lossy().into_owned(),
        remote_root,
        backup_root: local_root.join("_backups").to_string_lossy().into_owned(),
        ignore: vec!["/index.php".into()],
        ..Connection::for_connector(&connector)
    }
}

#[test]
#[ignore = "needs a real server"]
fn uploads_get_the_site_owner_and_skip_ignored_files() {
    let local_root = std::env::temp_dir().join(format!("mirai-upload-test-{}", std::process::id()));
    let connection = test_connection(&local_root);
    let pulled = remote::pull_files(&connection, &["old/page.php".into()]).unwrap();
    assert!(pulled[0].downloaded, "{pulled:?}");
    write_local(&local_root, "old/page.php", "changed");
    write_local(&local_root, "new/deep/page.php", "new");
    write_local(&local_root, "new/index.php", "not the shared one");
    write_local(&local_root, "index.php", "must never go up");
    let files: Vec<String> = ["old/page.php", "new/deep/page.php", "new/index.php", "index.php"].map(String::from).to_vec();
    let mut results = Vec::new();
    remote::upload_files_each(&connection, &files, true, |result| results.push(result)).unwrap();
    let pulled_ignored = remote::pull_files(&connection, &["index.php".into()]).unwrap();
    let root = remote::shell_quote(&connection.remote_root);
    let owners = remote::run_ssh(&connection, &format!("find {root} -mindepth 1 -printf '%u:%g %m %P\\n' | sort -k3; echo shared:; cat {root}/index.php"), None).unwrap();
    println!("{results:#?}\n{pulled_ignored:#?}\n{owners}");
    let local_index = std::fs::read_to_string(local_root.join("index.php")).unwrap();
    std::fs::remove_dir_all(&local_root).unwrap();

    for result in &results {
        assert_eq!(result.uploaded, result.file != "index.php", "{result:?}");
    }
    let wanted = setting("MIRAI_TEST_OWNER");
    for line in owners.lines().take_while(|line| *line != "shared:") {
        assert!(line.starts_with(&format!("{wanted} ")), "wrong owner: {line}");
    }
    assert!(owners.contains("shared:\nshared"), "the shared index.php was replaced");
    assert!(!pulled_ignored[0].downloaded && local_index == "must never go up", "an ignored file was pulled over the local one");
}

#[test]
#[ignore = "needs a real database"]
fn copies_a_live_table_to_the_local_database() {
    let connections = office::mysql::load();
    let find = |name: String| connections.iter().find(|connection| connection.name == name).cloned().expect("connection");
    let (live, local) = (find(setting("MIRAI_TEST_LIVE")), find(setting("MIRAI_TEST_LOCAL")));
    let (live_database, table) = (setting("MIRAI_TEST_LIVE_DB"), setting("MIRAI_TEST_TABLE"));
    let count = format!("SELECT COUNT(*) FROM `{table}`");
    let outcome = office::db_jobs::pull_database(&live, &live_database, Some(vec![table]), &local, LOCAL_TEST_DATABASE, Default::default(), |_| {});
    let local_rows = office::mysql::run(&local, LOCAL_TEST_DATABASE, &count).map(|grid| grid.rows);
    outcome.unwrap();
    assert_eq!(local_rows.unwrap(), office::mysql::run(&live, &live_database, &count).unwrap().rows);
}
