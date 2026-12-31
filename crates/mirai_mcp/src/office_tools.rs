//! Office tools for Claude and workers: status, backup, check, pull, diff, and the mirai-mysql tools.
//! Upload is two steps (office_prepare_upload, office_upload) and only runs after the user approves it in the window.

use anyhow::{Context, Result};
use office::Connection;
use serde_json::{Value, json};

fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn files_property() -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": "Paths relative to the project root, or absolute paths inside it" })
}

fn tool(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    json!({ "name": name, "description": description, "inputSchema": { "type": "object", "required": required, "properties": properties } })
}

pub fn tool_list() -> Vec<Value> {
    let folder = || text("Any path inside the project (its root, or a file in it)");
    vec![
        tool("connectors_list", "Servers Mirai can reach (name, host, user, has key, which projects use them). No secrets.", &[], json!({})),
        tool("connector_test", "Log in to one connector with its key and say whether it works (read-only).", &["connector_id"], json!({ "connector_id": text("Connector id from connectors_list") })),
        tool("office_status", "The project's server connection (no secrets): name, host, remote root, backup folder, database, ready or not.", &["folder"], json!({ "folder": folder() })),
        tool("office_backup", "Copy files into a new timestamped local backup folder. Local only, no server.", &["folder", "files"], json!({ "folder": folder(), "files": files_property() })),
        tool("office_check", "Read-only: compare files with the server (one md5sum over SSH). Status per file: same, modified, local_only, remote_only, missing_both.", &["folder", "files"], json!({ "folder": folder(), "files": files_property() })),
        tool("office_pull", "Before editing office files: back up each local copy, then download the server version of any stale or missing file. Never uploads.", &["folder", "files"], json!({ "folder": folder(), "files": files_property() })),
        tool("office_diff", "Unified diff of one file, server copy → local copy. Downloads nothing into the project.", &["folder", "file"], json!({ "folder": folder(), "file": text("One file") })),
        tool(
            "office_upload_list",
            "Read-only, no server call: files threads changed in this project (plus queued files) that were not uploaded since, grouped by thread. The user uploads them from Mirai's file tree.",
            &["folder"],
            json!({ "folder": folder() }),
        ),
        tool(
            "office_prepare_upload",
            "Upload step 1 of 2. Writes nothing to the server. Per file: overwrite, create or skip with the reason. A file goes only if Mirai pulled it (office_pull), it has a local backup (office_backup), and the server copy is unchanged since the pull. Returns a single-use token valid 5 minutes.",
            &["folder", "files"],
            json!({ "folder": folder(), "files": files_property(), "include_new": { "type": "boolean", "description": "Also create files that are not on the server yet. Only for files the task really created." } }),
        ),
        tool(
            "office_upload",
            "Upload step 2 of 2: the token from office_prepare_upload and the SAME file list. Mirai shows the plan to the user and waits up to 5 minutes; only an approved plan is uploaded (server copy backed up first, md5 verified after). Refused or no answer = nothing sent. If the user turned on Upload without asking, the plan goes at once.",
            &["folder", "files", "token"],
            json!({ "folder": folder(), "files": files_property(), "token": text("Token from office_prepare_upload") }),
        ),
        tool("office_upload_queue", "Add files to the project's upload list so the user sees them in Mirai's file tree. Never uploads.", &["folder", "files"], json!({ "folder": folder(), "files": files_property() })),
        tool("mysql_connections", "List all MySQL connections (id, name, kind, method). No passwords.", &[], json!({})),
        tool(
            "mysql_query",
            "Run a query on a MySQL connection. Live connections: SELECT/SHOW/DESCRIBE/EXPLAIN only, auto LIMIT. Local connections: any SQL, multiple statements allowed. Give `folder` instead of connection and database to use the project's database (Settings → Projects → Database).",
            &["sql"],
            json!({ "connection": text("Connection id from mysql_connections"), "database": text("Database name"), "folder": folder(), "sql": text("SQL statement(s)") }),
        ),
        tool(
            "mysql_schema",
            "Get schema info: tables list (no table arg), or columns and indexes for one table. Give `folder` instead of connection and database to use the project's database.",
            &[],
            json!({ "connection": text("Connection id"), "database": text("Database name"), "folder": folder(), "table": text("Optional: table name for detailed schema") }),
        ),
        tool(
            "mysql_compare",
            "Compare schemas of two connections: tables, columns, indexes. Empty tables list = all tables from connection A.",
            &["a", "a_database", "b", "b_database"],
            json!({ 
                "a": text("First connection id"), 
                "a_database": text("First database name"), 
                "b": text("Second connection id"), 
                "b_database": text("Second database name"),
                "tables": { "type": "array", "items": { "type": "string" }, "description": "Tables to compare (empty = all from A)" }
            }),
        ),
        tool(
            "mysql_pull_tables",
            "Pull tables from live connection to local: dump, create database, load. Progress reported per table.",
            &["live", "live_database", "local", "local_database"],
            json!({ 
                "live": text("Live connection id"), 
                "live_database": text("Live database name"), 
                "tables": { "type": "array", "items": { "type": "string" }, "description": "Tables to pull" },
                "local": text("Local connection id"), 
                "local_database": text("Local database name") 
            }),
        ),
    ]
}

pub fn is_office_tool(name: &str) -> bool {
    name.starts_with("office_") || name.starts_with("connector") || name.starts_with("mysql_")
}

fn connectors_list() -> Value {
    let links = office::connection::links();
    let connectors: Vec<Value> = office::connection::connectors()
        .iter()
        .map(|connector| {
            let projects: Vec<&String> = links.iter().filter(|link| link.connector_id == connector.id).map(|link| &link.local_root).collect();
            json!({ "id": connector.id, "name": connector.name, "host": connector.host, "port": connector.port, "user": connector.user, "hasKey": !connector.key_path.is_empty(), "projects": projects })
        })
        .collect();
    json!({ "connectors": connectors })
}

fn connection(arguments: &Value) -> Result<Connection> {
    let folder = arguments.get("folder").and_then(Value::as_str).context("folder is required")?;
    office::connection_for(folder).with_context(|| format!("no office server for {folder}; set one in Mirai → Settings → Projects → Office server"))
}

fn files(arguments: &Value) -> Vec<String> {
    arguments.get("files").and_then(Value::as_array).map(|files| files.iter().filter_map(|file| file.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn status(connection: &Connection) -> Value {
    json!({
        "name": connection.name,
        "connector": connection.connector_id,
        "localRoot": connection.local_root,
        "host": connection.host,
        "remoteRoot": connection.remote_root,
        "backupFolder": connection.backup_root().join(&connection.name),
        "protocol": connection.protocol_name(),
        "mysqlConnection": connection.mysql_connection,
        "database": connection.database,
        "ignore": connection.ignore,
        "readyForServer": connection.is_ready_for_ssh(),
        "autoBackup": connection.auto_backup,
    })
}

/// Runs one office tool (blocking work goes to a worker thread).
pub async fn run(name: &str, arguments: &Value) -> Result<Value> {
    let name = name.to_string();
    let arguments = arguments.clone();
    tokio::task::spawn_blocking(move || office::mysql::with_source("Claude or worker (MCP)", || run_blocking(&name, &arguments))).await?
}

fn run_blocking(name: &str, arguments: &Value) -> Result<Value> {
    if name == "connectors_list" {
        return Ok(connectors_list());
    }
    if name == "connector_test" {
        let id = arguments.get("connector_id").and_then(Value::as_str).context("connector_id is required")?;
        let connector = office::connection::connectors().into_iter().find(|connector| connector.id == id).with_context(|| format!("no connector {id}"))?;
        return Ok(match office::remote::test_connection(&Connection::for_connector(&connector)) {
            Ok(message) => json!({ "connector": id, "ok": true, "message": message }),
            Err(error) => json!({ "connector": id, "ok": false, "error": error.to_string() }),
        });
    }
    if name == "mysql_connections" {
        let connections = office::mysql::load();
        let list: Vec<Value> = connections
            .iter()
            .map(|conn| {
                json!({
                    "id": conn.id,
                    "name": conn.name,
                    "kind": conn.kind,
                    "method": conn.method,
                    "host": conn.host,
                    "port": conn.port,
                })
            })
            .collect();
        return Ok(json!({ "connections": list }));
    }
    if name.starts_with("mysql_") && name != "mysql_connections" {
        let text_argument = |key: &str| arguments.get(key).and_then(Value::as_str).filter(|value| !value.is_empty()).map(String::from);
        let project = text_argument("folder").and_then(|folder| office::connection_for(&folder));
        let project_connection = project.as_ref().map(|project| project.mysql_connection.clone()).filter(|id| !id.is_empty());
        let project_database = project.as_ref().map(|project| project.database.clone()).filter(|database| !database.is_empty());
        let connection_id = text_argument("connection")
            .or_else(|| text_argument("a"))
            .or_else(|| text_argument("live"))
            .or(project_connection)
            .context("connection id is required (or a folder whose project has a database in Settings → Projects)")?;
        let connections = office::mysql::load();
        let connection = connections.iter().find(|conn| conn.id == connection_id).with_context(|| format!("no MySQL connection {connection_id}"))?;
        let text_argument = |key: &str| text_argument(key).or_else(|| (key == "database").then(|| project_database.clone()).flatten());

        match name {
            "mysql_query" => {
                let database = text_argument("database").context("database is required")?;
                let sql = text_argument("sql").context("sql is required")?;
                let grid = office::mysql::run(connection, &database, &sql)?;
                return Ok(json!({ "columns": grid.columns, "rows": grid.rows, "millis": grid.millis }));
            }
            "mysql_schema" => {
                let database = text_argument("database").context("database is required")?;
                if let Some(table) = text_argument("table") {
                    let columns = office::mysql::columns(connection, &database, &table)?;
                    let indexes = office::mysql::indexes(connection, &database, &table)?;
                    return Ok(json!({ "table": table, "columns": columns, "indexes": indexes }));
                } else {
                    let tables = office::mysql::tables(connection, &database)?;
                    return Ok(json!({ "database": database, "tables": tables }));
                }
            }
            "mysql_compare" => {
                let a_db = text_argument("a_database").context("a_database is required")?;
                let b_id = text_argument("b").context("b connection id is required")?;
                let b_db = text_argument("b_database").context("b_database is required")?;
                let b = connections.iter().find(|conn| conn.id == b_id).with_context(|| format!("no MySQL connection {b_id}"))?;
                let tables: Vec<String> = arguments
                    .get("tables")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                let diffs = office::mysql_compare::compare(connection, &a_db, b, &b_db, &tables)?;
                return Ok(json!({ "diffs": diffs }));
            }
            "mysql_pull_tables" => {
                let live_db = text_argument("live_database").context("live_database is required")?;
                let local_id = text_argument("local").context("local connection id is required")?;
                let local_db = text_argument("local_database").context("local_database is required")?;
                let local = connections.iter().find(|conn| conn.id == local_id).with_context(|| format!("no MySQL connection {local_id}"))?;
                let tables: Vec<String> = arguments
                    .get("tables")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                let files = office::mysql::pull_tables(connection, &live_db, &tables, local, &local_db, |_index, _table| {})?;
                return Ok(json!({ "pulled": tables.len(), "dumpFiles": files }));
            }
            _ => {}
        }
    }
    let connection = connection(arguments)?;
    let text_argument = |key: &str| arguments.get(key).and_then(Value::as_str).map(String::from);
    match name {
        "office_status" => Ok(status(&connection)),
        "office_backup" => {
            let result = office::backup::backup_files(&connection, &files(arguments))?;
            Ok(json!({ "backupFolder": result.folder, "copied": result.copied.iter().map(|(file, _)| file).collect::<Vec<_>>(), "skipped": result.skipped }))
        }
        "office_check" => Ok(json!({ "project": connection.name, "files": office::remote::check_files(&connection, &files(arguments))? })),
        "office_pull" => Ok(json!({ "project": connection.name, "files": office::remote::pull_files(&connection, &files(arguments))? })),
        "office_prepare_upload" => {
            let include_new = arguments.get("include_new").and_then(Value::as_bool).unwrap_or(false);
            Ok(serde_json::to_value(office::upload_gate::prepare(&connection, &files(arguments), include_new)?)?)
        }
        "office_upload" => {
            let token = text_argument("token").context("token is required")?;
            let asked_by = text_argument("asked_by").unwrap_or_else(|| "An agent".into());
            let ask_user = !agent::store::load_preferences().upload_without_asking;
            let thread = text_argument("asked_by_thread");
            let approved = office::upload_gate::request(&connection, &token, &files(arguments), &asked_by, thread.as_deref(), ask_user)?;
            let mut results = Vec::new();
            // Each file reaches the chat card as soon as it is done.
            let sent = office::remote::upload_files_each(&approved.connection, &approved.files, false, |result| {
                office::upload_gate::file_done(approved.id, &result);
                results.push(result);
            });
            office::upload_gate::finished(approved.id);
            office::upload_gate::log_upload(&approved.connection, &asked_by, if ask_user { "approved by you" } else { "sent without asking (your setting)" }, &results);
            sent?;
            Ok(json!({ "project": approved.connection.name, "files": results }))
        }
        "office_upload_queue" => Ok(json!({ "project": connection.name, "queued": office::upload_list::queue_add(&connection, &files(arguments))? })),
        "office_diff" => {
            let file = text_argument("file").context("file is required")?;
            Ok(json!({ "file": file, "diff": office::remote::diff_file(&connection, &file)? }))
        }
        other => Ok(json!({ "error": format!("unknown office tool {other}") })),
    }
}
