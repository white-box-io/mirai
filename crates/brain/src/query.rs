//! What agents ask the brain. Every answer is short plain text sized for a model's context:
//! where things are, what a file is for, what it touches, and what other agents already learned.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

use crate::{index, store};

const WEEK_MILLIS: i64 = 7 * 24 * 60 * 60 * 1000;
const EVENT_KEEP_MILLIS: i64 = 30 * 24 * 60 * 60 * 1000;
const EVENT_KEEP_ROWS: i64 = 50_000;
const SYMBOLS_ON_CARD: usize = 30;
const LINKS_ON_CARD: usize = 12;
const NOTE_LINES_KEPT: usize = 6;

pub const HOW_TO_USE: &str = "Ask the brain before reading: brain_find \"words or a name\" finds files and definitions, brain_file <path> tells what a file is, what it defines (with line ranges) and what uses it, brain_code <name> shows just one function or type, brain_related <path> lists its neighbours. Read only the lines you need. After you learn something another agent would want, save it with brain_note.";

/// Lines of one definition shown at most; the rest is named so the agent can read on.
const CODE_LINES: usize = 160;

/// The key of the node an agent means: an exact path, the same path in another case, a folder, or a package folder.
pub fn lookup(connection: &Connection, relative: &str) -> rusqlite::Result<Option<(i64, String, String)>> {
    let candidates = [relative.to_string(), format!("pkg:{relative}"), format!("dir:{relative}")];
    for key in &candidates {
        let found = connection
            .query_row("select id, key, kind from nodes where key = ?1 collate nocase order by key = ?1 desc limit 1", params![key], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// The project at a glance: size, languages, packages or main folders, what agents work on this week, newest notes.
pub fn overview(connection: &Connection, budget_tokens: usize) -> rusqlite::Result<String> {
    let project: String = connection.query_row("select name from nodes where kind = 'project'", [], |row| row.get(0)).optional()?.unwrap_or_default();
    let files = all_files(connection)?;
    let total_lines: i64 = files.iter().map(|file| file.1).sum();
    let mut lines = vec![format!("Project {project}: {} files, {} lines. {}", files.len(), total_lines, languages(connection, total_lines)?)];
    let packages = packages(connection)?;
    if packages.is_empty() {
        lines.push("Main folders:".into());
        lines.extend(main_folders(&files).into_iter().map(|(folder, count, size)| format!("- {folder}/ ({count} files, {size} lines)")));
    } else {
        lines.push(format!("Packages ({}):", packages.len()));
        for (folder, name, purpose) in &packages {
            let (count, size) = files.iter().filter(|(key, _)| folder.is_empty() || key.starts_with(&format!("{folder}/"))).fold((0, 0), |(count, size), file| (count + 1, size + file.1));
            let place = if folder.is_empty() { "root".to_string() } else { folder.clone() };
            lines.push(format!("- {name} ({place}, {count} files, {size} lines){}", dash(&short(purpose, 120))));
        }
    }
    let hot = hot_files(connection, 8)?;
    if !hot.is_empty() {
        lines.push("Agents worked on this week:".into());
        lines.extend(hot.into_iter().map(|(key, reads, edits)| format!("- {key} ({reads} reads, {edits} edits)")));
    }
    let mut statement = connection.prepare("select n.key, c.purpose, c.notes, c.gotchas, c.author, c.updated from cards c join nodes n on n.id = c.node order by c.updated desc limit 6")?;
    let notes: Vec<String> = statement
        .query_map([], |row| {
            let text = [row.get::<_, String>(3)?, row.get::<_, String>(2)?, row.get::<_, String>(1)?].into_iter().find(|text| !text.trim().is_empty()).unwrap_or_default();
            Ok(format!("- {} ({} {}): {}", display_key(&row.get::<_, String>(0)?), row.get::<_, String>(4)?, ago(row.get(5)?), short(last_line(&text), 140)))
        })?
        .collect::<rusqlite::Result<_>>()?;
    if !notes.is_empty() {
        lines.push("Newest notes from agents:".into());
        lines.extend(notes);
    }
    lines.push(HOW_TO_USE.into());
    Ok(within_budget(lines, budget_tokens))
}

/// Files and definitions matching the words, best first. Exact symbol names come first with their line.
pub fn find(connection: &Connection, query: &str, limit: usize) -> rusqlite::Result<String> {
    let words = words(query);
    if words.is_empty() {
        return Ok("Give a few words (what the code does) or a name (function, type, file).".into());
    }
    let mut out = Vec::new();
    let mut definitions = Vec::new();
    let mut statement = connection.prepare_cached("select n.key, s.kind, s.name, s.line, s.end_line from symbols s join nodes n on n.id = s.node where s.name = ?1 collate nocase order by n.key limit 8")?;
    for name in definition_names(query, &words) {
        for row in statement.query_map(params![name], |row| Ok(format!("- {} {} → {}:{}-{}", row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(0)?, row.get::<_, i64>(3)?, row.get::<_, i64>(4)?)))? {
            let row = row?;
            if !definitions.contains(&row) {
                definitions.push(row);
            }
        }
    }
    if !definitions.is_empty() {
        out.push("Defined:".to_string());
        out.extend(definitions.into_iter().take(limit));
    }
    let heat = week_activity(connection)?;
    let stems: Vec<String> = words.iter().map(|word| stem(word)).collect();
    let expression = stems.iter().map(|word| format!("\"{word}\"*")).collect::<Vec<_>>().join(" OR ");
    let mut search = connection.prepare_cached(
        "select n.id, n.key, n.kind, coalesce(nullif(c.purpose, ''), n.purpose), search.path || ' ' || search.names || ' ' || search.purpose, bm25(search, 4.0, 3.0, 2.0)
         from search join nodes n on n.id = search.rowid left join cards c on c.node = n.id where search match ?1 order by bm25(search, 4.0, 3.0, 2.0) limit 80",
    )?;
    let mut found: Vec<(f64, i64, String, String, String)> = search
        .query_map(params![expression], |row| {
            let haystack = row.get::<_, String>(4)?.to_lowercase();
            let coverage = stems.iter().filter(|word| haystack.contains(word.as_str())).count() as f64;
            let id: i64 = row.get(0)?;
            let activity = heat.get(&id).copied().unwrap_or(0) as f64;
            let score = coverage * 10.0 - row.get::<_, f64>(5)? + (1.0 + activity).ln();
            Ok((score, id, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    found.sort_by(|first, second| second.0.total_cmp(&first.0));
    if !found.is_empty() {
        out.push("Files:".to_string());
    }
    let mut matching = connection.prepare_cached("select kind, name, line from symbols where node = ?1 order by line")?;
    for (_, id, key, kind, purpose) in found.into_iter().take(limit) {
        let hits: Vec<String> = matching
            .query_map(params![id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?)))?
            .flatten()
            .filter(|(_, name, _)| stems.iter().any(|word| name.to_lowercase().contains(word.as_str())))
            .take(4)
            .map(|(kind, name, line)| format!("{kind} {name} :{line}"))
            .collect();
        let label = if kind == "package" { format!("package {}", display_key(&key)) } else { display_key(&key) };
        let hits = if hits.is_empty() { String::new() } else { format!(" [{}]", hits.join(", ")) };
        out.push(format!("- {label}{}{hits}", dash(&short(&purpose, 140))));
    }
    if out.is_empty() {
        return Ok(format!("Nothing in the brain matches \"{query}\". Try other words, or a part of a file name."));
    }
    Ok(out.join("\n"))
}

/// The definition names the query asks for that the brain knows, each with how many definitions it has.
pub fn exact_names(connection: &Connection, query: &str) -> rusqlite::Result<Vec<(String, usize)>> {
    let words = words(query);
    let mut statement = connection.prepare_cached("select count(*) from symbols where name = ?1 collate nocase")?;
    let mut found: Vec<(String, usize)> = Vec::new();
    for name in definition_names(query, &words) {
        let count: i64 = statement.query_row(params![name], |row| row.get(0))?;
        if count > 0 && !found.iter().any(|(known, _)| known.eq_ignore_ascii_case(name)) {
            found.push((name.to_string(), count as usize));
        }
    }
    Ok(found)
}

/// One file's card: what it is, what it defines (with line ranges to read just that part), what it uses
/// and what uses it, what changes with it, notes from agents, and this week's activity.
pub fn file_card(connection: &Connection, relative: &str) -> rusqlite::Result<Option<String>> {
    let Some((id, key, kind)) = lookup(connection, relative)? else { return Ok(None) };
    if kind != "file" {
        return container_card(connection, id, &key, &kind).map(Some);
    }
    let (lang, line_count, purpose): (String, i64, String) = connection.query_row("select lang, lines, purpose from nodes where id = ?1", params![id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    let package = package_of(connection, &key)?;
    let mut out = vec![format!("{key} · {lang} · {line_count} lines{}", package.map(|name| format!(" · package {name}")).unwrap_or_default())];
    let card = card(connection, id)?;
    match &card {
        Some(card) if !card.purpose.is_empty() => out.push(format!("What it is ({} {}): {}", card.author, ago(card.updated), card.purpose)),
        _ if !purpose.is_empty() => out.push(format!("What it is (its own comment): {purpose}")),
        _ => out.push("What it is: no note yet. Once you know, save one line with brain_note field=purpose.".into()),
    }
    if let Some(card) = &card {
        if !card.notes.is_empty() {
            out.push(format!("Notes: {}", card.notes.replace('\n', " | ")));
        }
        if !card.gotchas.is_empty() {
            out.push(format!("Watch out: {}", card.gotchas.replace('\n', " | ")));
        }
        if card.stale {
            out.push("The notes were written before the file last changed: check them, then save the note again.".into());
        }
    }
    let mut statement = connection.prepare_cached("select kind, name, args, line, end_line from symbols where node = ?1 order by line")?;
    let symbols: Vec<String> = statement
        .query_map(params![id], |row| {
            let (kind, name, args, line, end): (String, String, String, i64, i64) = (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?);
            let args = if matches!(kind.as_str(), "fn" | "method") { format!("({args})") } else { String::new() };
            Ok(if end > line { format!("{kind} {name}{args} :{line}-{end}") } else { format!("{kind} {name}{args} :{line}") })
        })?
        .collect::<rusqlite::Result<_>>()?;
    if !symbols.is_empty() {
        let more = symbols.len().saturating_sub(SYMBOLS_ON_CARD);
        let shown = symbols.iter().take(SYMBOLS_ON_CARD).cloned().collect::<Vec<_>>().join(", ");
        out.push(format!("Defines ({}): {shown}{}", symbols.len(), if more > 0 { format!(", +{more} more") } else { String::new() }));
    }
    push_links(&mut out, "Uses", &linked(connection, id, "imports", false)?);
    push_links(&mut out, "Used by", &linked(connection, id, "imports", true)?);
    let together: Vec<String> = linked_weighted(connection, id)?.into_iter().map(|(key, count)| format!("{key} ({count}×)")).collect();
    push_links(&mut out, "Changes together with", &together);
    let learned: Vec<String> = linked_learned(connection, id)?.into_iter().map(|(key, count)| format!("{key} ({count} tasks)")).collect();
    push_links(&mut out, "Agents used it with", &learned);
    if let Some(activity) = activity_line(connection, id)? {
        out.push(activity);
    }
    Ok(Some(out.join("\n")))
}

/// A folder or package: what is inside, biggest first.
fn container_card(connection: &Connection, id: i64, key: &str, kind: &str) -> rusqlite::Result<String> {
    let (name, purpose): (String, String) = connection.query_row("select name, purpose from nodes where id = ?1", params![id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    let folder = key.trim_start_matches("dir:").trim_start_matches("pkg:");
    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let mut files: Vec<(String, i64, String)> = Vec::new();
    let mut statement = connection.prepare("select n.key, n.lines, coalesce(nullif(c.purpose, ''), n.purpose) from nodes n left join cards c on c.node = n.id where n.kind = 'file' and n.key like ?1 || '%' escape '\\'")?;
    for row in statement.query_map(params![prefix.replace('%', "\\%").replace('_', "\\_")], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))? {
        files.push(row?);
    }
    files.sort_by(|first, second| second.1.cmp(&first.1));
    let total: i64 = files.iter().map(|file| file.1).sum();
    let mut out = vec![format!("{kind} {name} ({}) · {} files · {total} lines{}", if folder.is_empty() { "root" } else { folder }, files.len(), dash(&purpose))];
    out.extend(files.iter().take(25).map(|(key, lines, purpose)| format!("- {} ({lines}){}", key.strip_prefix(&prefix).unwrap_or(key), dash(&short(purpose, 100)))));
    if files.len() > 25 {
        out.push(format!("+{} smaller files", files.len() - 25));
    }
    if kind == "package" {
        push_links(&mut out, "Depends on", &linked_names(connection, id, false)?);
        push_links(&mut out, "Used by packages", &linked_names(connection, id, true)?);
    }
    Ok(out.join("\n"))
}

/// The files around one file, each with why: it uses it, is used by it, changes with it, or sits beside it.
pub fn related(connection: &Connection, relative: &str, limit: usize) -> rusqlite::Result<Option<String>> {
    let Some((id, key, kind)) = lookup(connection, relative)? else { return Ok(None) };
    if kind != "file" {
        return related_container(connection, id, &key, &kind, limit).map(Some);
    }
    let mut scored: HashMap<String, (f64, Vec<String>)> = HashMap::new();
    let mut add = |key: String, score: f64, reason: String| {
        let entry = scored.entry(key).or_default();
        entry.0 += score;
        entry.1.push(reason);
    };
    linked(connection, id, "imports", false)?.into_iter().for_each(|other| add(other, 3.0, "imported by it".into()));
    linked(connection, id, "imports", true)?.into_iter().for_each(|other| add(other, 3.0, "imports it".into()));
    linked_weighted(connection, id)?.into_iter().for_each(|(other, count)| add(other, 1.0 + f64::from(count) / 2.0, format!("changed together {count}×")));
    linked_learned(connection, id)?
        .into_iter()
        .for_each(|(other, count)| add(other, (1.0 + f64::from(count) * 0.75).min(6.0), format!("agents used them together in {count} task{}", if count == 1 { "" } else { "s" })));
    let folder = crate::resolve::parent(&key).to_string();
    let mut siblings = connection.prepare_cached("select key from nodes where kind = 'file' and parent = (select parent from nodes where id = ?1) and id != ?1 order by lines desc limit 6")?;
    for sibling in siblings.query_map(params![id], |row| row.get::<_, String>(0))?.flatten() {
        add(sibling, 0.5, format!("same folder {folder}/"));
    }
    let mut ranked: Vec<(String, (f64, Vec<String>))> = scored.into_iter().collect();
    ranked.sort_by(|first, second| second.1.0.total_cmp(&first.1.0).then(first.0.cmp(&second.0)));
    let mut out = vec![format!("Around {key}:")];
    let mut purpose = connection.prepare_cached("select coalesce(nullif(c.purpose, ''), n.purpose) from nodes n left join cards c on c.node = n.id where n.key = ?1")?;
    for (other, (_, reasons)) in ranked.into_iter().take(limit) {
        let what: String = purpose.query_row(params![other], |row| row.get(0)).optional()?.unwrap_or_default();
        out.push(format!("- {other} ({}){}", reasons.join(", "), dash(&short(&what, 100))));
    }
    if out.len() == 1 {
        out.push("Nothing links to it yet.".into());
    }
    Ok(Some(out.join("\n")))
}

/// Around a package: the packages it depends on and the ones that use it. Around a folder: its biggest files.
fn related_container(connection: &Connection, id: i64, key: &str, kind: &str, limit: usize) -> rusqlite::Result<String> {
    let mut out = vec![format!("Around {kind} {}:", display_key(key))];
    if kind == "package" {
        for (incoming, reason) in [(false, "it depends on this"), (true, "depends on it")] {
            let sql = if incoming {
                "select n.key, n.purpose from links l join nodes n on n.id = l.src where l.dst = ?1 and l.kind = 'depends_on' order by n.name"
            } else {
                "select n.key, n.purpose from links l join nodes n on n.id = l.dst where l.src = ?1 and l.kind = 'depends_on' order by n.name"
            };
            let mut statement = connection.prepare_cached(sql)?;
            for row in statement.query_map(params![id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?.take(limit) {
                let (other, purpose) = row?;
                out.push(format!("- package {} ({reason}){}", display_key(&other), dash(&short(&purpose, 100))));
            }
        }
    } else {
        let folder = display_key(key);
        let prefix = if folder == "project" { String::new() } else { format!("{folder}/") };
        let mut statement = connection.prepare_cached(
            "select n.key, coalesce(nullif(c.purpose, ''), n.purpose) from nodes n left join cards c on c.node = n.id where n.kind = 'file' and n.key like ?1 || '%' escape '\\' order by n.lines desc limit ?2",
        )?;
        for row in statement.query_map(params![prefix.replace('%', "\\%").replace('_', "\\_"), limit as i64], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))? {
            let (other, purpose) = row?;
            out.push(format!("- {other} (inside, among the biggest){}", dash(&short(&purpose, 100))));
        }
    }
    if out.len() == 1 {
        out.push("Nothing links to it yet.".into());
    }
    Ok(out.join("\n"))
}

/// What agents did lately, for one file or the whole project, newest first.
pub fn history(connection: &Connection, relative: Option<&str>, limit: usize) -> rusqlite::Result<String> {
    let node = match relative {
        Some(relative) => match lookup(connection, relative)? {
            Some((id, _, _)) => Some(id),
            None => return Ok(format!("Not in the brain: {relative}")),
        },
        None => None,
    };
    let mut statement = connection.prepare_cached(
        "select e.time, e.agent, e.kind, n.key from events e join nodes n on n.id = e.node where ?1 is null or e.node = ?1 order by e.time desc, e.rowid desc limit ?2",
    )?;
    let rows: Vec<String> = statement
        .query_map(params![node, limit as i64], |row| Ok(format!("- {} {} {} {}", ago(row.get(0)?), or_someone(row.get(1)?), row.get::<_, String>(2)?, row.get::<_, String>(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(if rows.is_empty() { "No agent activity recorded yet.".into() } else { rows.join("\n") })
}

/// Saves what an agent learned. `purpose` replaces the one-line summary; `notes` and `gotchas` keep the newest lines.
pub fn note(connection: &Connection, relative: &str, field: &str, text: &str, author: &str) -> rusqlite::Result<Result<String, String>> {
    let Some((id, key, _)) = lookup(connection, relative)? else { return Ok(Err(format!("Not in the brain: {relative}. Use a project-relative path."))) };
    let field = match field {
        "purpose" | "notes" | "gotchas" => field,
        "note" => "notes",
        "gotcha" | "warning" => "gotchas",
        _ => return Ok(Err("field is purpose, notes or gotchas".into())),
    };
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Ok(Err("text is empty".into()));
    }
    let old = card(connection, id)?.unwrap_or_default();
    let value = if field == "purpose" {
        short(&text, 300)
    } else {
        let existing = if field == "notes" { old.notes } else { old.gotchas };
        let mut lines: Vec<String> = existing.lines().filter(|line| !line.trim().is_empty() && line.trim() != text).map(String::from).collect();
        lines.push(short(&text, 300));
        let skip = lines.len().saturating_sub(NOTE_LINES_KEPT);
        lines.into_iter().skip(skip).collect::<Vec<_>>().join("\n")
    };
    let hash: i64 = connection.query_row("select hash from nodes where id = ?1", params![id], |row| row.get(0))?;
    connection.execute("insert or ignore into cards(node) values (?1)", params![id])?;
    connection.execute(
        &format!("update cards set {field} = ?2, author = ?3, source_hash = ?4, status = 'fresh', updated = ?5 where node = ?1"),
        params![id, value, if author.trim().is_empty() { "agent" } else { author.trim() }, hash, store::now_millis()],
    )?;
    index::update_search(connection, id)?;
    Ok(Ok(format!("Saved to {}.", display_key(&key))))
}

/// One agent action on a file (`read`, `reread`, `edit`). Unknown paths are ignored. Old events are pruned.
pub fn record(connection: &Connection, thread: &str, agent: &str, kind: &str, relative: &str) -> rusqlite::Result<bool> {
    let Some((id, _, node_kind)) = lookup(connection, relative)? else { return Ok(false) };
    if node_kind != "file" {
        return Ok(false);
    }
    let now = store::now_millis();
    if !thread.is_empty() {
        learn(connection, thread, id, now)?;
    }
    connection.execute("insert into events(time, thread, agent, kind, node) values (?1, ?2, ?3, ?4, ?5)", params![now, thread, agent, kind, id])?;
    if connection.last_insert_rowid() % 256 == 0 {
        connection.execute("delete from events where time < ?1", params![now - EVENT_KEEP_MILLIS])?;
        connection.execute(
            "delete from events where rowid in (select rowid from events order by time limit max(0, (select count(*) from events) - ?1))",
            params![EVENT_KEEP_ROWS],
        )?;
    }
    Ok(true)
}

/// How far back files used in one task still count as used together.
const LEARN_WINDOW_MILLIS: i64 = 30 * 60 * 1000;
/// Files of the same task a new file gets linked to at most.
const LEARN_PARTNERS: i64 = 12;
/// A learned link stops growing here, so one long task cannot drown out the rest.
const LEARN_MAX_WEIGHT: f64 = 50.;

/// The brain learns like a synapse: the first time a task touches a file, the link between that file
/// and each file the same task touched in the last half hour grows by one (`used_with`, both ways).
/// Re-reading a file in the same task teaches nothing new. Links grow as agents keep working, and
/// brain_file and brain_related show them, so the next agent knows what belongs together.
fn learn(connection: &Connection, thread: &str, id: i64, now: i64) -> rusqlite::Result<()> {
    let since = now - LEARN_WINDOW_MILLIS;
    let seen: i64 = connection.query_row("select count(*) from events where thread = ?1 and node = ?2 and time >= ?3", params![thread, id, since], |row| row.get(0))?;
    if seen > 0 {
        return Ok(());
    }
    let mut partners = connection.prepare_cached(
        "select node from events where thread = ?1 and time >= ?2 and node != ?3 group by node order by max(time) desc limit ?4",
    )?;
    let others: Vec<i64> = partners.query_map(params![thread, since, id, LEARN_PARTNERS], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut grow = connection.prepare_cached(
        "insert into links(src, dst, kind, weight) values (?1, ?2, 'used_with', 1)
         on conflict(src, dst, kind) do update set weight = min(weight + 1, ?3)",
    )?;
    for other in others {
        grow.execute(params![id, other, LEARN_MAX_WEIGHT])?;
        grow.execute(params![other, id, LEARN_MAX_WEIGHT])?;
    }
    Ok(())
}

/// The source of a definition by name, optionally inside one file: its doc comment and body with line
/// numbers, so an agent reads one function instead of the whole file. At most three matches.
pub fn code(connection: &Connection, root: &std::path::Path, relative: Option<&str>, name: &str) -> rusqlite::Result<String> {
    let name = name.trim().rsplit("::").next().unwrap_or_default().trim_end_matches("()").trim();
    if name.is_empty() {
        return Ok("Give the name of a function, method, type or constant.".into());
    }
    let file = match relative.filter(|path| !path.is_empty()) {
        Some(path) => match lookup(connection, path)? {
            Some((_, key, kind)) if kind == "file" => Some(key),
            _ => return Ok(format!("Not a file in the brain: {path}")),
        },
        None => None,
    };
    let mut statement = connection.prepare_cached(
        "select n.key, s.kind, s.name, s.line, s.end_line from symbols s join nodes n on n.id = s.node
         where (s.name = ?1 collate nocase or (?2 is not null and s.name like '%' || ?1 || '%')) and (?2 is null or n.key = ?2)
         order by s.name = ?1 collate nocase desc, n.key, s.line limit 4",
    )?;
    let matches: Vec<(String, String, String, i64, i64)> = statement.query_map(params![name, file], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
    if matches.is_empty() {
        return Ok(format!("No definition named {name}{}. brain_find \"{name}\" searches by words.", file.map(|file| format!(" in {file}")).unwrap_or_default()));
    }
    let mut out = Vec::new();
    if matches.len() > 3 {
        out.push(format!("More than three definitions match {name}; the first three are shown. Pass path to pick one."));
    }
    for (key, kind, found, line, end) in matches.into_iter().take(3) {
        let Ok(text) = std::fs::read_to_string(root.join(&key)) else {
            out.push(format!("{kind} {found} in {key} :{line}-{end}, but the file could not be read."));
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        let body_start = (line.max(1) as usize).min(lines.len().max(1));
        let mut start = body_start;
        while start > 1 && body_start - start < 15 && is_leading_comment(lines[start - 2]) {
            start -= 1;
        }
        let last = (end.max(line) as usize).min(lines.len());
        let shown_last = last.min(start + CODE_LINES - 1);
        out.push(format!("{kind} {found} · {key}:{start}-{last}"));
        out.extend((start..=shown_last).map(|number| format!("{number:>5}| {}", lines[number - 1])));
        if shown_last < last {
            out.push(format!("… {} more lines, read {key} lines {}-{last}", last - shown_last, shown_last + 1));
        }
    }
    Ok(out.join("\n"))
}

fn is_leading_comment(line: &str) -> bool {
    let line = line.trim_start();
    ["///", "//", "#[", "/**", "* ", "*/", "#", "@", "--"].iter().any(|start| line.starts_with(start)) || line == "*"
}

#[derive(Default)]
struct Card {
    purpose: String,
    notes: String,
    gotchas: String,
    author: String,
    updated: i64,
    stale: bool,
}

fn card(connection: &Connection, id: i64) -> rusqlite::Result<Option<Card>> {
    connection
        .query_row("select purpose, notes, gotchas, author, updated, status from cards where node = ?1", params![id], |row| {
            Ok(Card { purpose: row.get(0)?, notes: row.get(1)?, gotchas: row.get(2)?, author: row.get(3)?, updated: row.get(4)?, stale: row.get::<_, String>(5)? == "stale" })
        })
        .optional()
}

fn all_files(connection: &Connection) -> rusqlite::Result<Vec<(String, i64)>> {
    let mut statement = connection.prepare_cached("select key, lines from nodes where kind = 'file'")?;
    let files = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect();
    files
}

fn packages(connection: &Connection) -> rusqlite::Result<Vec<(String, String, String)>> {
    let mut statement = connection.prepare_cached("select key, name, purpose from nodes where kind = 'package' order by key")?;
    let packages = statement.query_map([], |row| Ok((row.get::<_, String>(0)?.trim_start_matches("pkg:").to_string(), row.get(1)?, row.get(2)?)))?.collect();
    packages
}

/// The package whose folder holds the file (deepest wins).
fn package_of(connection: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    Ok(packages(connection)?.into_iter().filter(|(folder, _, _)| folder.is_empty() || key.starts_with(&format!("{folder}/"))).max_by_key(|(folder, _, _)| folder.len()).map(|(_, name, _)| name))
}

fn languages(connection: &Connection, total_lines: i64) -> rusqlite::Result<String> {
    let mut statement = connection.prepare_cached("select lang, sum(lines) from nodes where kind = 'file' group by lang order by 2 desc limit 5")?;
    let parts: Vec<String> = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))?
        .flatten()
        .filter(|(_, lines)| total_lines > 0 && lines * 100 / total_lines >= 2)
        .map(|(lang, lines)| format!("{lang} {}%", lines * 100 / total_lines))
        .collect();
    Ok(parts.join(", "))
}

/// Top folders one and two levels down with at least three files, biggest first.
fn main_folders(files: &[(String, i64)]) -> Vec<(String, usize, i64)> {
    let mut folders: HashMap<String, (usize, i64)> = HashMap::new();
    for (key, lines) in files {
        let parts: Vec<&str> = key.split('/').collect();
        for depth in 1..=2.min(parts.len().saturating_sub(1)) {
            let entry = folders.entry(parts[..depth].join("/")).or_default();
            entry.0 += 1;
            entry.1 += lines;
        }
    }
    let mut list: Vec<(String, usize, i64)> = folders.into_iter().filter(|(_, (count, _))| *count >= 3).map(|(folder, (count, lines))| (folder, count, lines)).collect();
    list.sort_by(|first, second| second.2.cmp(&first.2).then(first.0.cmp(&second.0)));
    list.truncate(25);
    list
}

fn hot_files(connection: &Connection, limit: usize) -> rusqlite::Result<Vec<(String, i64, i64)>> {
    let mut statement = connection.prepare_cached(
        "select n.key, sum(e.kind in ('read', 'reread')), sum(e.kind = 'edit') from events e join nodes n on n.id = e.node where e.time > ?1 group by e.node order by count(*) desc limit ?2",
    )?;
    let hot = statement.query_map(params![store::now_millis() - WEEK_MILLIS, limit as i64], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?.collect();
    hot
}

fn week_activity(connection: &Connection) -> rusqlite::Result<HashMap<i64, i64>> {
    let mut statement = connection.prepare_cached("select node, count(*) from events where time > ?1 group by node")?;
    let activity = statement.query_map(params![store::now_millis() - WEEK_MILLIS], |row| Ok((row.get(0)?, row.get(1)?)))?.collect();
    activity
}

fn activity_line(connection: &Connection, id: i64) -> rusqlite::Result<Option<String>> {
    let (reads, rereads, edits): (i64, i64, i64) = connection.query_row(
        "select coalesce(sum(kind = 'read'), 0), coalesce(sum(kind = 'reread'), 0), coalesce(sum(kind = 'edit'), 0) from events where node = ?1 and time > ?2",
        params![id, store::now_millis() - WEEK_MILLIS],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    if reads + rereads + edits == 0 {
        return Ok(None);
    }
    let last: Option<(i64, String, String)> =
        connection.query_row("select time, agent, kind from events where node = ?1 order by time desc, rowid desc limit 1", params![id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional()?;
    let last = last.map(|(time, agent, kind)| format!("; last {} {kind} {}", or_someone(agent), ago(time))).unwrap_or_default();
    Ok(Some(format!("This week: {reads} reads, {rereads} re-reads, {edits} edits{last}")))
}

fn linked(connection: &Connection, id: i64, kind: &str, incoming: bool) -> rusqlite::Result<Vec<String>> {
    let sql = if incoming {
        "select n.key from links l join nodes n on n.id = l.src where l.dst = ?1 and l.kind = ?2 order by n.key"
    } else {
        "select n.key from links l join nodes n on n.id = l.dst where l.src = ?1 and l.kind = ?2 order by n.key"
    };
    let mut statement = connection.prepare_cached(sql)?;
    let keys = statement.query_map(params![id, kind], |row| row.get(0))?.collect();
    keys
}

fn linked_names(connection: &Connection, id: i64, incoming: bool) -> rusqlite::Result<Vec<String>> {
    let sql = if incoming {
        "select n.name from links l join nodes n on n.id = l.src where l.dst = ?1 and l.kind = 'depends_on' order by n.name"
    } else {
        "select n.name from links l join nodes n on n.id = l.dst where l.src = ?1 and l.kind = 'depends_on' order by n.name"
    };
    let mut statement = connection.prepare_cached(sql)?;
    let names = statement.query_map(params![id], |row| row.get(0))?.collect();
    names
}

fn linked_weighted(connection: &Connection, id: i64) -> rusqlite::Result<Vec<(String, u32)>> {
    linked_by_weight(connection, id, "changes_with")
}

/// Files agents used together with this one, strongest first (`used_with` links the brain learned).
fn linked_learned(connection: &Connection, id: i64) -> rusqlite::Result<Vec<(String, u32)>> {
    linked_by_weight(connection, id, "used_with")
}

fn linked_by_weight(connection: &Connection, id: i64, kind: &str) -> rusqlite::Result<Vec<(String, u32)>> {
    let mut statement = connection.prepare_cached("select n.key, l.weight from links l join nodes n on n.id = l.dst where l.src = ?1 and l.kind = ?2 order by l.weight desc, n.key limit 8")?;
    let keys = statement.query_map(params![id, kind], |row| Ok((row.get(0)?, row.get::<_, f64>(1)? as u32)))?.collect();
    keys
}

fn push_links(out: &mut Vec<String>, label: &str, keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let more = keys.len().saturating_sub(LINKS_ON_CARD);
    let shown = keys.iter().take(LINKS_ON_CARD).cloned().collect::<Vec<_>>().join(", ");
    out.push(format!("{label} ({}): {shown}{}", keys.len(), if more > 0 { format!(", +{more} more") } else { String::new() }));
}

/// Words that say nothing about code; left out of a search.
const STOP_WORDS: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "be", "of", "to", "in", "on", "at", "by", "for", "from", "with", "and", "or", "not", "it", "its", "this", "that",
    "these", "how", "what", "where", "which", "who", "why", "when", "does", "do", "did", "we", "i", "my", "our", "code", "file", "files", "find", "get", "gets",
];

fn tokens(query: &str) -> impl Iterator<Item = &str> {
    query.split(|character: char| !(character.is_alphanumeric() || character == '_')).filter(|word| !word.is_empty())
}

fn words(query: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in tokens(query) {
        let lower = word.to_lowercase();
        if lower.chars().count() >= 2 && !STOP_WORDS.contains(&lower.as_str()) && !words.contains(&lower) && words.len() < 8 {
            words.push(lower);
        }
    }
    words
}

/// The names to look up as exact definitions. A one- or two-word query is all names; in a longer
/// sentence only words written like code (snake_case, camelCase, Type::path) count, so "how a tool call
/// works" does not list every `fn tool`.
fn definition_names<'a>(query: &'a str, words: &'a [String]) -> Vec<&'a str> {
    let query = query.trim();
    if !query.contains(char::is_whitespace) {
        return vec![query.rsplit("::").next().unwrap_or(query)];
    }
    if words.len() <= 2 {
        return words.iter().map(String::as_str).filter(|word| word.len() >= 3).collect();
    }
    tokens(query).filter(|word| word.contains('_') || word.chars().skip(1).any(char::is_uppercase)).collect()
}

/// A rough English stem, so "reads" finds `read` and "counted" finds `count`. Used as an FTS prefix.
fn stem(word: &str) -> String {
    if word.contains('_') {
        return word.to_string();
    }
    for ending in ["ings", "ing", "ies", "ed", "es", "s"] {
        if let Some(root) = word.strip_suffix(ending).filter(|root| root.chars().count() >= 3) {
            return if ending == "ies" { format!("{root}y") } else { root.to_string() };
        }
    }
    word.to_string()
}

fn within_budget(lines: Vec<String>, budget_tokens: usize) -> String {
    let mut out = Vec::new();
    let mut used = 0;
    let total = lines.len();
    for (index, line) in lines.into_iter().enumerate() {
        let cost = context::estimate(&line) + 1;
        if used + cost > budget_tokens && index + 1 < total {
            out.push("(cut to fit; brain_find or brain_file for more)".to_string());
            break;
        }
        used += cost;
        out.push(line);
    }
    out.join("\n")
}

fn display_key(key: &str) -> String {
    match key {
        "" => "project".into(),
        _ => key.trim_start_matches("dir:").trim_start_matches("pkg:").to_string(),
    }
}

fn dash(text: &str) -> String {
    if text.trim().is_empty() { String::new() } else { format!(": {text}") }
}

fn last_line(text: &str) -> &str {
    text.lines().last().unwrap_or(text)
}

fn or_someone(agent: String) -> String {
    if agent.is_empty() { "an agent".into() } else { agent }
}

pub fn short(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let cut: String = text.chars().take(limit).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head))
}

pub fn ago(millis: i64) -> String {
    let seconds = (store::now_millis() - millis).max(0) / 1000;
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{}m ago", seconds / 60),
        3600..86400 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86400),
    }
}
