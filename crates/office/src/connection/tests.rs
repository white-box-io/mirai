use super::*;

#[test]
fn jsonc_comments_and_trailing_commas_go() {
    let text = "{\n // note\n \"url\": \"https://a.b/c\", /* block */\n \"list\": [1, 2,],\n}";
    let value: serde_json::Value = serde_json::from_str(&strip_json_comments(text)).unwrap();
    assert_eq!(value["url"], "https://a.b/c");
    assert_eq!(value["list"].as_array().unwrap().len(), 2);
}

#[test]
fn remote_path_maps_inside_the_root_only() {
    let connection = Connection { local_root: "F:\\site".into(), remote_root: "/home/site/public_html".into(), ..Default::default() };
    assert_eq!(connection.remote_path("admin/a.php").unwrap(), "/home/site/public_html/admin/a.php");
    assert_eq!(connection.remote_path("F:\\site\\b.php").unwrap(), "/home/site/public_html/b.php");
    assert!(connection.remote_path("F:\\other\\c.php").is_err());
    assert!(connection.remote_path("F:\\site-two\\c.php").is_err());
}

#[test]
fn ignore_list_matches_names_and_paths() {
    let connection = Connection { ignore: vec![".git".into(), "_Memory".into(), "assets/big/".into()], ..Default::default() };
    assert!(connection.is_ignored(".git/config"));
    assert!(connection.is_ignored("app/_Memory/notes.md"));
    assert!(connection.is_ignored("assets/big/a.png"));
    assert!(!connection.is_ignored("assets/bigger/a.png"));
    assert!(!connection.is_ignored("app/index.php"));
}

#[test]
fn ignore_entry_with_a_leading_slash_is_the_root_only() {
    let connection = Connection { ignore: vec!["/index.php".into(), "/logs/".into(), "/".into()], ..Default::default() };
    assert!(connection.is_ignored("index.php"));
    assert!(connection.is_ignored("logs\\today.log"));
    assert!(!connection.is_ignored("admin/index.php"));
    assert!(!connection.is_ignored("admin/logs/today.log"));
}

#[test]
fn sftp_json_ignore_globs_become_names() {
    let config = Some(serde_json::json!({ "ignore": ["**/.vscode/**", "**/.git/**", "/node_modules", "*.log"] }));
    assert_eq!(sftp_ignore_list(&config), vec![".vscode", ".git", "/node_modules"]);
}

#[test]
fn old_connector_json_defaults_to_ssh_with_key() {
    let connector: Connector = serde_json::from_str(r#"{"id":"a","name":"A","host":"h","user":"u","key_path":"C:\\k"}"#).unwrap();
    assert_eq!(connector.port, 22);
    assert_eq!((effective_protocol(&connector.protocol), effective_auth(&connector.auth)), ("ssh", "key"));
    let connection = Connection::for_connector(&connector);
    assert!(!connection.uses_password());
    assert_eq!(connection.effective_port(), 22);
}

#[test]
fn protocol_and_auth_pick_the_login() {
    let ftp = Connection { protocol: "FTP".into(), port: 22, ..Default::default() };
    assert!(ftp.uses_password());
    assert_eq!(ftp.effective_port(), 21);
    let password_ssh = Connection { auth: "password".into(), host: "h".into(), user: "u".into(), remote_root: "/r".into(), ..Default::default() };
    assert!(password_ssh.is_ready_for_ssh());
    assert_eq!(effective_protocol("weird"), "ssh");
}

#[test]
fn link_name_comes_from_connector_and_last_folder() {
    assert_eq!(link_name_from("acme-server", "/home/x/public_html/ACME_NEW"), "acme-server-acme-new");
    assert_eq!(link_name_from("Acme Server", "/a/b/"), "acme-server-b");
}

#[test]
fn ids_are_readable_and_unique() {
    let existing = vec![Connector { id: "acme-co".into(), ..Default::default() }];
    assert_eq!(unique_id("Acme.co", &existing), "acme-co-2");
    assert_eq!(unique_id("  ", &[]), "server");
}

/// Old single file → connectors + links, connector shared by host and user; then resolve and refuse removal.
#[test]
fn old_file_migrates_and_links_resolve() {
    let _lock = crate::TEST_HOME_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let home = std::env::temp_dir().join(format!("mirai-connectors-test-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    unsafe { std::env::set_var("MIRAI_HOME", &home) };
    let old = |root: &str, name: &str| Connection {
        name: name.into(),
        local_root: root.into(),
        host: "server.example".into(),
        user: "root".into(),
        key_path: "C:\\keys\\id".into(),
        remote_root: format!("/srv/{name}"),
        port: 22,
        auto_backup: true,
        ..Default::default()
    };
    std::fs::write(home.join("connections.json"), serde_json::to_vec(&vec![old("F:\\a", "a"), old("F:\\b", "b")]).unwrap()).unwrap();
    assert_eq!(connectors().len(), 1, "same host and user share one connector");
    assert_eq!(links().len(), 2);
    let resolved = connection_for("F:\\b\\x.php").unwrap();
    assert_eq!((resolved.remote_root.as_str(), resolved.key_path.as_str()), ("/srv/b", "C:\\keys\\id"));
    assert!(remove_connector(&resolved.connector_id).is_err(), "in use");
    let _ = std::fs::remove_dir_all(home);
}
