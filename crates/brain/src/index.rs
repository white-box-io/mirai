//! Keeps `brain.db` in step with the files: re-reads only files whose size or time changed, then re-links
//! imports, packages and the files that change together in git.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

use context::symbols::{Language, SymbolKind};
use rusqlite::{Connection, params};
use serde_json::Value;

use crate::resolve::{self, Resolver};
use crate::{scan, store};

const MAX_LINE_CHARS: usize = 2000;
const CO_CHANGE_COMMITS: &str = "400";
const CO_CHANGE_MIN: u32 = 3;
const CO_CHANGE_MAX_FILES: usize = 40;
const CO_CHANGE_PARTNERS: usize = 8;

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RefreshStats {
    pub files: usize,
    pub changed: usize,
    pub removed: usize,
    pub millis: u64,
}

struct Known {
    id: i64,
    modified: i64,
    bytes: i64,
    hash: i64,
}

/// Brings the whole project up to date. Cheap when little changed: unchanged files are only stat'ed.
pub fn refresh(connection: &mut Connection, root: &Path) -> rusqlite::Result<RefreshStats> {
    let started = Instant::now();
    let found = scan::walk(root);
    let transaction = connection.transaction()?;
    let mut folders = Folders::load(&transaction, root)?;
    let known = known_files(&transaction)?;
    let mut stats = RefreshStats { files: found.len(), ..Default::default() };
    let mut seen = HashSet::new();
    for (relative, full, metadata) in &found {
        seen.insert(relative.as_str());
        let (modified, bytes) = (scan::modified_millis(metadata), metadata.len() as i64);
        let old = known.get(relative);
        if old.is_some_and(|old| old.modified == modified && old.bytes == bytes) {
            continue;
        }
        if index_path(&transaction, &mut folders, relative, full, modified, bytes, old)? {
            stats.changed += 1;
        }
    }
    for (key, old) in &known {
        if !seen.contains(key.as_str()) {
            store::delete_node(&transaction, old.id)?;
            stats.removed += 1;
        }
    }
    if stats.changed + stats.removed > 0 || store::meta(&transaction, "linked").is_none() {
        link_packages(&transaction, root, folders.project)?;
        link_imports(&transaction)?;
        drop_empty_folders(&transaction)?;
        store::set_meta(&transaction, "linked", "1")?;
    }
    link_changes(&transaction, root)?;
    store::set_meta(&transaction, "refreshed", &store::now_millis().to_string())?;
    transaction.commit()?;
    stats.millis = started.elapsed().as_millis() as u64;
    Ok(stats)
}

/// Brings one file up to date (or removes it when it is gone). True when its content changed.
pub fn refresh_file(connection: &mut Connection, root: &Path, relative: &str) -> rusqlite::Result<bool> {
    let full = root.join(relative);
    let transaction = connection.transaction()?;
    let known = known_file(&transaction, relative)?;
    let changed = match std::fs::metadata(&full) {
        Ok(metadata) if metadata.is_file() && metadata.len() <= scan::MAX_FILE_BYTES && scan::is_indexed(relative) => {
            let (modified, bytes) = (scan::modified_millis(&metadata), metadata.len() as i64);
            if known.as_ref().is_some_and(|old| old.modified == modified && old.bytes == bytes) {
                false
            } else {
                let mut folders = Folders::load(&transaction, root)?;
                index_path(&transaction, &mut folders, relative, &full, modified, bytes, known.as_ref())?
            }
        }
        _ => match &known {
            Some(old) => {
                store::delete_node(&transaction, old.id)?;
                drop_empty_folders(&transaction)?;
                true
            }
            None => false,
        },
    };
    if changed {
        link_imports(&transaction)?;
    }
    transaction.commit()?;
    Ok(changed)
}

fn known_files(connection: &Connection) -> rusqlite::Result<HashMap<String, Known>> {
    let mut statement = connection.prepare("select key, id, modified, bytes, hash from nodes where kind = 'file'")?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, Known { id: row.get(1)?, modified: row.get(2)?, bytes: row.get(3)?, hash: row.get(4)? })))?;
    let known = rows.collect();
    known
}

fn known_file(connection: &Connection, relative: &str) -> rusqlite::Result<Option<Known>> {
    use rusqlite::OptionalExtension;
    connection
        .query_row("select id, modified, bytes, hash from nodes where kind = 'file' and key = ?1", params![relative], |row| {
            Ok(Known { id: row.get(0)?, modified: row.get(1)?, bytes: row.get(2)?, hash: row.get(3)? })
        })
        .optional()
}

/// Reads one file and writes it when its bytes changed. True when the content changed.
fn index_path(connection: &Connection, folders: &mut Folders, relative: &str, full: &Path, modified: i64, bytes: i64, old: Option<&Known>) -> rusqlite::Result<bool> {
    let Ok(raw) = std::fs::read(full) else { return Ok(false) };
    if raw.iter().take(8000).any(|byte| *byte == 0) {
        return Ok(false);
    }
    let hash = scan::hash(&raw);
    if let Some(old) = old.filter(|old| old.hash == hash) {
        connection.execute("update nodes set modified = ?2, bytes = ?3 where id = ?1", params![old.id, modified, bytes])?;
        return Ok(false);
    }
    write_file(connection, folders, relative, &String::from_utf8_lossy(&raw), modified, bytes, hash)?;
    Ok(true)
}

fn write_file(connection: &Connection, folders: &mut Folders, relative: &str, text: &str, modified: i64, bytes: i64, hash: i64) -> rusqlite::Result<i64> {
    let lang = scan::lang(relative);
    let purpose = scan::purpose(lang, text);
    let specs = scan::import_specs(lang, text).join("\n");
    let lines = text.lines().count() as i64;
    let parent = folders.ensure(connection, resolve::parent(relative))?;
    let name = relative.rsplit('/').next().unwrap_or(relative);
    let id: i64 = connection.query_row(
        "insert into nodes(kind, key, parent, name, lang, lines, bytes, hash, modified, purpose, specs) values ('file', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         on conflict(key) do update set parent = excluded.parent, name = excluded.name, lang = excluded.lang, lines = excluded.lines, bytes = excluded.bytes,
         hash = excluded.hash, modified = excluded.modified, purpose = excluded.purpose, specs = excluded.specs returning id",
        params![relative, parent, name, lang, lines, bytes, hash, modified, purpose, specs],
        |row| row.get(0),
    )?;
    connection.execute("delete from symbols where node = ?1", params![id])?;
    {
        let mut insert = connection.prepare_cached("insert into symbols(node, name, kind, line, end_line, args) values (?1, ?2, ?3, ?4, ?5, ?6)")?;
        for symbol in symbols_of(relative, text) {
            insert.execute(params![id, symbol.name, kind_name(symbol.kind), symbol.line as i64, symbol.end_line as i64, symbol.args])?;
        }
    }
    // An agent's card written for older content is kept, marked stale, until someone checks it again.
    // A card the user wrote (pinned) stays as they wrote it.
    connection.execute("update cards set status = 'stale' where node = ?1 and source_hash != ?2 and status != 'pinned'", params![id, hash])?;
    update_search(connection, id)?;
    Ok(id)
}

fn symbols_of(relative: &str, text: &str) -> Vec<context::symbols::Symbol> {
    let Some(language) = Language::from_path(Path::new(relative)) else { return Vec::new() };
    if text.lines().any(|line| line.len() > MAX_LINE_CHARS) {
        return Vec::new();
    }
    context::symbols::extract(language, text)
}

pub fn kind_name(kind: SymbolKind) -> &'static str {
    match kind {
        SymbolKind::Function => "fn",
        SymbolKind::Method => "method",
        SymbolKind::Class => "type",
        SymbolKind::Const => "const",
        SymbolKind::Selector => "selector",
    }
}

/// Rebuilds the search row of one node from its path, symbol names, own purpose and any agent card.
pub fn update_search(connection: &Connection, id: i64) -> rusqlite::Result<()> {
    let (kind, key, name, purpose): (String, String, String, String) =
        connection.query_row("select kind, key, name, purpose from nodes where id = ?1", params![id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
    let card: String = connection
        .query_row("select purpose || ' ' || notes || ' ' || gotchas from cards where node = ?1", params![id], |row| row.get(0))
        .unwrap_or_default();
    let mut names = vec![scan::name_words(name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem))];
    let mut statement = connection.prepare_cached("select distinct name from symbols where node = ?1")?;
    for symbol in statement.query_map(params![id], |row| row.get::<_, String>(0))?.flatten() {
        let words = scan::name_words(&symbol);
        names.push(if words == symbol { symbol } else { format!("{symbol} {words}") });
    }
    let path = if kind == "package" { key.trim_start_matches("pkg:").to_string() } else { key };
    connection.execute("delete from search where rowid = ?1", params![id])?;
    connection.execute("insert into search(rowid, path, names, purpose) values (?1, ?2, ?3, ?4)", params![id, path, names.join(" "), format!("{purpose} {card}").trim()])?;
    Ok(())
}

/// Folder nodes, made on demand so the map can draw the project as nested boxes.
struct Folders {
    project: i64,
    ids: HashMap<String, i64>,
}

impl Folders {
    fn load(connection: &Connection, root: &Path) -> rusqlite::Result<Folders> {
        let name = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let project = upsert_node(connection, "project", "", None, &name)?;
        let mut statement = connection.prepare("select key, id from nodes where kind = 'folder'")?;
        let ids = statement.query_map([], |row| Ok((row.get::<_, String>(0)?.trim_start_matches("dir:").to_string(), row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(Folders { project, ids })
    }

    fn ensure(&mut self, connection: &Connection, folder: &str) -> rusqlite::Result<i64> {
        if folder.is_empty() {
            return Ok(self.project);
        }
        if let Some(id) = self.ids.get(folder) {
            return Ok(*id);
        }
        let parent = self.ensure(connection, resolve::parent(folder))?;
        let id = upsert_node(connection, "folder", &format!("dir:{folder}"), Some(parent), folder.rsplit('/').next().unwrap_or(folder))?;
        self.ids.insert(folder.to_string(), id);
        Ok(id)
    }
}

fn upsert_node(connection: &Connection, kind: &str, key: &str, parent: Option<i64>, name: &str) -> rusqlite::Result<i64> {
    connection.query_row(
        "insert into nodes(kind, key, parent, name) values (?1, ?2, ?3, ?4) on conflict(key) do update set parent = excluded.parent, name = excluded.name returning id",
        params![kind, key, parent, name],
        |row| row.get(0),
    )
}

fn drop_empty_folders(connection: &Connection) -> rusqlite::Result<()> {
    while connection.execute("delete from nodes where kind = 'folder' and not exists (select 1 from nodes child where child.parent = nodes.id)", [])? > 0 {}
    Ok(())
}

/// Re-links every file's imports from the specs saved with it. No file is read again.
fn link_imports(connection: &Connection) -> rusqlite::Result<()> {
    let mut statement = connection.prepare("select id, key, specs from nodes where kind = 'file'")?;
    let files: Vec<(i64, String, String)> = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let ids: HashMap<&str, i64> = files.iter().map(|(id, key, _)| (key.as_str(), *id)).collect();
    let resolver = Resolver::new(files.iter().map(|(_, key, _)| key.as_str()));
    connection.execute("delete from links where kind = 'imports'", [])?;
    let mut insert = connection.prepare_cached("insert or ignore into links(src, dst, kind) values (?1, ?2, 'imports')")?;
    for (id, key, specs) in &files {
        for spec in specs.lines() {
            if let Some(target) = resolver.resolve(key, spec).and_then(|target| ids.get(target)).filter(|target| *target != id) {
                insert.execute(params![id, target])?;
            }
        }
    }
    Ok(())
}

struct Manifest {
    folder: String,
    name: String,
    description: String,
    dependencies: Vec<String>,
}

/// Package nodes from Cargo.toml, package.json and composer.json, with `depends_on` links between them.
fn link_packages(connection: &Connection, root: &Path, project: i64) -> rusqlite::Result<()> {
    let mut statement = connection.prepare("select key from nodes where kind = 'file' and name in ('Cargo.toml', 'package.json', 'composer.json') order by key")?;
    let manifest_paths: Vec<String> = statement.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut manifests: Vec<Manifest> = Vec::new();
    for relative in manifest_paths {
        let folder = resolve::parent(&relative).to_string();
        if manifests.iter().any(|manifest| manifest.folder == folder) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(&relative)) else { continue };
        let parsed = if relative.ends_with("Cargo.toml") { cargo_manifest(&text) } else { json_manifest(&text) };
        if let Some((name, description, dependencies)) = parsed {
            manifests.push(Manifest { folder, name, description, dependencies });
        }
    }
    let keep: HashSet<String> = manifests.iter().map(|manifest| format!("pkg:{}", manifest.folder)).collect();
    let mut old = connection.prepare("select id, key from nodes where kind = 'package'")?;
    for (id, key) in old.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()? {
        if !keep.contains(&key) {
            store::delete_node(connection, id)?;
        }
    }
    connection.execute("delete from links where kind = 'depends_on'", [])?;
    let mut ids: HashMap<&str, i64> = HashMap::new();
    for manifest in &manifests {
        let id = upsert_node(connection, "package", &format!("pkg:{}", manifest.folder), Some(project), &manifest.name)?;
        connection.execute("update nodes set purpose = ?2 where id = ?1", params![id, manifest.description])?;
        update_search(connection, id)?;
        ids.insert(manifest.name.as_str(), id);
    }
    for manifest in &manifests {
        for dependency in &manifest.dependencies {
            if let (Some(source), Some(target)) = (ids.get(manifest.name.as_str()), ids.get(dependency.as_str())) {
                connection.execute("insert or ignore into links(src, dst, kind) values (?1, ?2, 'depends_on')", params![source, target])?;
            }
        }
    }
    Ok(())
}

fn cargo_manifest(text: &str) -> Option<(String, String, Vec<String>)> {
    let (mut section, mut name, mut description, mut dependencies) = (String::new(), String::new(), String::new(), Vec::new());
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.trim_matches(['[', ']']).trim().to_string();
            if let Some(dependency) = section.strip_prefix("dependencies.") {
                dependencies.push(dependency.to_string());
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        let value = value.trim().trim_matches('"').to_string();
        match section.as_str() {
            "package" if key == "name" => name = value,
            "package" if key == "description" => description = value,
            "dependencies" | "build-dependencies" => dependencies.push(key.split('.').next().unwrap_or(key).trim().to_string()),
            other if other.starts_with("target.") && other.ends_with(".dependencies") => dependencies.push(key.split('.').next().unwrap_or(key).trim().to_string()),
            _ => {}
        }
    }
    (!name.is_empty()).then_some((name, description, dependencies))
}

fn json_manifest(text: &str) -> Option<(String, String, Vec<String>)> {
    let value: Value = serde_json::from_str(text).ok()?;
    let name = value["name"].as_str()?.to_string();
    let description = value["description"].as_str().unwrap_or_default().to_string();
    let dependencies = ["dependencies", "devDependencies", "require"].iter().filter_map(|field| value[*field].as_object()).flat_map(|map| map.keys().cloned()).collect();
    Some((name, description, dependencies))
}

/// `changes_with` links: files that kept changing in the same commits (last 400 commits), redone when HEAD moves.
fn link_changes(connection: &Connection, root: &Path) -> rusqlite::Result<()> {
    let Some(head) = git(root, &["rev-parse", "HEAD"]) else { return Ok(()) };
    let head = head.trim();
    if store::meta(connection, "git_head").as_deref() == Some(head) {
        return Ok(());
    }
    let Some(log) = git(root, &["log", "--no-merges", "-n", CO_CHANGE_COMMITS, "--name-only", "--relative", "--pretty=format:@@commit"]) else { return Ok(()) };
    let mut statement = connection.prepare("select key, id from nodes where kind = 'file'")?;
    let ids: HashMap<String, i64> = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut pairs: HashMap<(i64, i64), u32> = HashMap::new();
    for commit in log.split("@@commit") {
        let mut files: Vec<i64> = commit.lines().map(str::trim).filter_map(|line| ids.get(line).copied()).collect();
        files.sort_unstable();
        files.dedup();
        if files.len() < 2 || files.len() > CO_CHANGE_MAX_FILES {
            continue;
        }
        for (index, first) in files.iter().enumerate() {
            for second in &files[index + 1..] {
                *pairs.entry((*first, *second)).or_default() += 1;
            }
        }
    }
    let mut partners: HashMap<i64, Vec<(i64, u32)>> = HashMap::new();
    for ((first, second), count) in pairs.into_iter().filter(|(_, count)| *count >= CO_CHANGE_MIN) {
        partners.entry(first).or_default().push((second, count));
        partners.entry(second).or_default().push((first, count));
    }
    connection.execute("delete from links where kind = 'changes_with'", [])?;
    let mut insert = connection.prepare_cached("insert or ignore into links(src, dst, kind, weight) values (?1, ?2, 'changes_with', ?3)")?;
    for (source, mut list) in partners {
        list.sort_by(|first, second| second.1.cmp(&first.1).then(first.0.cmp(&second.0)));
        for (target, count) in list.into_iter().take(CO_CHANGE_PARTNERS) {
            insert.execute(params![source, target, f64::from(count)])?;
        }
    }
    store::set_meta(connection, "git_head", head)
}

fn git(root: &Path, arguments: &[&str]) -> Option<String> {
    let mut command = std::process::Command::new("git");
    command.current_dir(root).args(arguments);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
