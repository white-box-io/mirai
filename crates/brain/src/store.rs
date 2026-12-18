//! `brain.db` schema: nodes (project, folders, packages, files), links between them, symbols,
//! agent cards, activity events and full-text search.

use rusqlite::{Connection, OptionalExtension, params};

const SCHEMA_VERSION: i64 = 1;

/// Small page cache: the brain lives on disk, only what a query touches is in memory.
const CACHE_KIB: i64 = 2048;

pub fn open(path: &std::path::Path) -> rusqlite::Result<Connection> {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let connection = Connection::open(path)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    prepare(&connection)?;
    Ok(connection)
}

pub fn open_in_memory() -> rusqlite::Result<Connection> {
    let connection = Connection::open_in_memory()?;
    prepare(&connection)?;
    Ok(connection)
}

fn prepare(connection: &Connection) -> rusqlite::Result<()> {
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "cache_size", -CACHE_KIB)?;
    connection.pragma_update(None, "temp_store", "MEMORY")?;
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != SCHEMA_VERSION {
        // Still early: a schema change rebuilds the brain from the files.
        connection.execute_batch(DROP_ALL)?;
        connection.execute_batch(SCHEMA)?;
        connection.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    Ok(())
}

const DROP_ALL: &str = "
drop table if exists nodes; drop table if exists links; drop table if exists symbols; drop table if exists cards;
drop table if exists events; drop table if exists meta; drop table if exists search;
";

const SCHEMA: &str = "
create table nodes(
    id integer primary key,
    kind text not null,
    key text not null unique,
    parent integer,
    name text not null default '',
    lang text not null default '',
    lines integer not null default 0,
    bytes integer not null default 0,
    hash integer not null default 0,
    modified integer not null default 0,
    purpose text not null default '',
    specs text not null default ''
);
create index nodes_kind on nodes(kind);
create index nodes_parent on nodes(parent);
create table links(
    src integer not null,
    dst integer not null,
    kind text not null,
    weight real not null default 1,
    primary key(src, dst, kind)
) without rowid;
create index links_dst on links(dst, kind);
create table symbols(node integer not null, name text not null, kind text not null, line integer not null, end_line integer not null, args text not null default '');
create index symbols_node on symbols(node);
create index symbols_name on symbols(name collate nocase);
create table cards(
    node integer primary key,
    purpose text not null default '',
    notes text not null default '',
    gotchas text not null default '',
    author text not null default '',
    source_hash integer not null default 0,
    status text not null default 'fresh',
    updated integer not null default 0
);
create table events(time integer not null, thread text not null default '', agent text not null default '', kind text not null, node integer not null);
create index events_node on events(node, time);
create index events_time on events(time);
create table meta(key text primary key, value text not null);
create virtual table search using fts5(path, names, purpose, tokenize = 'unicode61');
";

pub fn meta(connection: &Connection, key: &str) -> Option<String> {
    connection.query_row("select value from meta where key = ?1", params![key], |row| row.get(0)).optional().ok().flatten()
}

pub fn set_meta(connection: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    connection.execute("insert into meta(key, value) values (?1, ?2) on conflict(key) do update set value = excluded.value", params![key, value])?;
    Ok(())
}

/// Removes a node and everything that points at it.
pub fn delete_node(connection: &Connection, id: i64) -> rusqlite::Result<()> {
    connection.execute("delete from links where src = ?1 or dst = ?1", params![id])?;
    connection.execute("delete from symbols where node = ?1", params![id])?;
    connection.execute("delete from cards where node = ?1", params![id])?;
    connection.execute("delete from events where node = ?1", params![id])?;
    connection.execute("delete from search where rowid = ?1", params![id])?;
    connection.execute("delete from nodes where id = ?1", params![id])?;
    Ok(())
}

pub fn now_millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}
