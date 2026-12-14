use super::*;

#[test]
fn grid_parses_tabs_escapes_and_null() {
    let output = "id\tname\ttext\n1\tJohn\thello\\tworld\n2\tNULL\tline1\\nline2\n3\tslash\ta\\\\b";
    let start = std::time::Instant::now();
    let grid = parse_grid(output, start);
    assert_eq!(grid.columns, vec!["id", "name", "text"]);
    assert_eq!(grid.rows.len(), 3);
    assert_eq!(grid.rows[0], vec!["1", "John", "hello\tworld"]);
    assert_eq!(grid.rows[1], vec!["2", "NULL", "line1\nline2"]);
    assert_eq!(grid.rows[2], vec!["3", "slash", "a\\b"]);
}

#[test]
fn identifier_validation() {
    assert!(validate_identifier("users").is_ok());
    assert!(validate_identifier("user_table").is_ok());
    assert!(validate_identifier("table$1").is_ok());
    assert!(validate_identifier("my-db").is_ok());
    assert!(validate_identifier("bad table").is_err());
    assert!(validate_identifier("evil'; DROP TABLE users--").is_err());
    assert!(validate_identifier("").is_err());
}

#[test]
fn live_queries_are_checked() {
    let _live = MysqlConnection { kind: MysqlKind::Live, ..Default::default() };
    assert!(crate::database::checked_query("DELETE FROM users").is_err());
}

#[test]
fn mysql_json_round_trip() {
    let _lock = crate::TEST_HOME_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let home = std::env::temp_dir().join(format!("mirai-mysql-test-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    unsafe { std::env::set_var("MIRAI_HOME", &home) };
    
    let connections = vec![
        MysqlConnection {
            id: "local".to_string(),
            name: "Local".to_string(),
            kind: MysqlKind::Local,
            method: MysqlMethod::Direct,
            user: "root".to_string(),
            ..Default::default()
        },
        MysqlConnection {
            id: "live".to_string(),
            name: "Live Server".to_string(),
            kind: MysqlKind::Live,
            method: MysqlMethod::SshExec,
            user: "dbuser".to_string(),
            connector_id: "ssh-1".to_string(),
            ..Default::default()
        },
    ];
    
    save(&connections).unwrap();
    let loaded = load();
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].id, "local");
    assert_eq!(loaded[1].method, MysqlMethod::SshExec);
    
    let _ = std::fs::remove_dir_all(home);
}
