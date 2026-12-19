//! What the Brain tab draws: every file with its size, purpose and recent activity, and the live
//! stream of agent actions. Two small queries; the tab builds its folder tree from the file list.

use rusqlite::{Connection, params};

/// Activity counts look back this far.
pub const ACTIVITY_WINDOW_MILLIS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq)]
pub struct MapFile {
    /// Project-relative path with forward slashes.
    pub path: String,
    pub lang: String,
    pub lines: u32,
    /// An agent's purpose line when one exists, else the file's own.
    pub purpose: String,
    pub has_notes: bool,
    pub reads: u32,
    pub rereads: u32,
    pub edits: u32,
    /// Millis of the newest action on the file, 0 when none in the window.
    pub last_time: i64,
    pub last_agent: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveEvent {
    pub time: i64,
    pub agent: String,
    pub thread: String,
    pub kind: String,
    pub path: String,
}

pub fn files(connection: &Connection, now: i64) -> rusqlite::Result<Vec<MapFile>> {
    let since = now - ACTIVITY_WINDOW_MILLIS;
    let mut statement = connection.prepare_cached(
        "select n.key, n.lang, n.lines, coalesce(nullif(c.purpose, ''), n.purpose),
                (coalesce(c.notes, '') <> '' or coalesce(c.gotchas, '') <> ''),
                coalesce(sum(e.kind = 'read'), 0), coalesce(sum(e.kind = 'reread'), 0), coalesce(sum(e.kind = 'edit'), 0),
                coalesce(max(e.time), 0),
                coalesce((select agent from events latest where latest.node = n.id order by latest.time desc, latest.rowid desc limit 1), '')
         from nodes n
         left join cards c on c.node = n.id
         left join events e on e.node = n.id and e.time >= ?1
         where n.kind = 'file'
         group by n.id
         order by n.key",
    )?;
    let rows = statement.query_map(params![since], |row| {
        Ok(MapFile {
            path: row.get(0)?,
            lang: row.get(1)?,
            lines: row.get::<_, i64>(2)?.max(0) as u32,
            purpose: row.get(3)?,
            has_notes: row.get(4)?,
            reads: row.get::<_, i64>(5)? as u32,
            rereads: row.get::<_, i64>(6)? as u32,
            edits: row.get::<_, i64>(7)? as u32,
            last_time: row.get(8)?,
            last_agent: row.get(9)?,
        })
    })?;
    rows.collect()
}

/// A link for the Brain tab's graph: `imports` (file src uses file dst), `changes_with` (files changed in
/// the same commits), `used_with` (agents used both in one task; listed once per pair, weight = tasks)
/// or `depends_on` (package src depends on package dst). A package's ends are its
/// folder as a prefix ending in '/', such as `crates/agent/`, so the graph can draw it between folders.
#[derive(Debug, Clone, PartialEq)]
pub struct MapLink {
    pub src: String,
    pub dst: String,
    pub kind: String,
    pub weight: f64,
}

pub fn links(connection: &Connection) -> rusqlite::Result<Vec<MapLink>> {
    let mut statement = connection.prepare_cached(
        "select a.key, b.key, l.kind, coalesce(l.weight, 1.0), a.kind
         from links l join nodes a on a.id = l.src join nodes b on b.id = l.dst
         where (a.kind = 'file' and b.kind = 'file' and l.kind in ('imports', 'changes_with', 'used_with') and (l.kind <> 'used_with' or a.id < b.id))
            or (a.kind = 'package' and b.kind = 'package' and l.kind = 'depends_on')",
    )?;
    let rows = statement.query_map([], |row| {
        let (src, dst): (String, String) = (row.get(0)?, row.get(1)?);
        let package = row.get::<_, String>(4)? == "package";
        let end = |key: String| if package { package_folder(&key) } else { key };
        Ok(MapLink { src: end(src), dst: end(dst), kind: row.get(2)?, weight: row.get(3)? })
    })?;
    rows.collect()
}

/// `pkg:crates/agent` becomes `crates/agent/`; a package at the project root becomes "".
fn package_folder(key: &str) -> String {
    let folder = key.strip_prefix("pkg:").unwrap_or(key).trim_matches('/');
    if folder.is_empty() || folder == "." { String::new() } else { format!("{folder}/") }
}

pub fn live(connection: &Connection, limit: usize) -> rusqlite::Result<Vec<LiveEvent>> {
    let mut statement = connection.prepare_cached(
        "select e.time, e.agent, e.thread, e.kind, n.key from events e join nodes n on n.id = e.node order by e.time desc, e.rowid desc limit ?1",
    )?;
    let rows = statement.query_map(params![limit as i64], |row| {
        Ok(LiveEvent { time: row.get(0)?, agent: row.get(1)?, thread: row.get(2)?, kind: row.get(3)?, path: row.get(4)? })
    })?;
    rows.collect()
}
