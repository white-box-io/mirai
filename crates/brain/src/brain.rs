//! Project brain: one SQLite file per project (`~/.mirai/projects/<key>/brain.db`) that knows every file,
//! what it is for, what it defines, what it uses and what uses it, which files change together, what agents
//! learned about it and what they did with it this week. Agents ask it before reading files, so they read
//! only the lines they need. It stays live: a file is re-read when its size or time changes, nothing else is.

pub mod cards;
pub mod feed;
mod index;
pub mod map;
mod query;
mod resolve;
mod scan;
mod shared;
mod store;
pub mod tools;

use std::path::{Path, PathBuf};

use rusqlite::Connection;

pub use index::RefreshStats;
pub use query::HOW_TO_USE;
pub use shared::{forget, open_roots, shared};

/// Tokens the overview may use unless the caller asks for another size.
pub const OVERVIEW_TOKENS: usize = 2500;

/// brain_find adds the code when the words name this many definitions or fewer.
const INLINE_DEFINITIONS: usize = 3;

pub struct Brain {
    root: PathBuf,
    connection: Connection,
}

/// Where a project's brain lives.
pub fn db_path(root: &Path) -> PathBuf {
    paths::mirai_dir().join("projects").join(context::repo_cache::project_key(root)).join("brain.db")
}

impl Brain {
    pub fn open(root: &Path) -> rusqlite::Result<Brain> {
        Self::open_at(root, &db_path(root))
    }

    pub fn open_at(root: &Path, db: &Path) -> rusqlite::Result<Brain> {
        Ok(Brain { root: root.to_path_buf(), connection: store::open(db)? })
    }

    pub fn in_memory(root: &Path) -> rusqlite::Result<Brain> {
        Ok(Brain { root: root.to_path_buf(), connection: store::open_in_memory()? })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Read-only access for views that draw the brain (the Brain tab).
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    /// When the last full refresh finished (unix millis), if ever.
    pub fn refreshed_at(&self) -> Option<i64> {
        store::meta(&self.connection, "refreshed").and_then(|value| value.parse().ok())
    }

    /// Brings the whole project up to date.
    pub fn refresh(&mut self) -> rusqlite::Result<RefreshStats> {
        index::refresh(&mut self.connection, &self.root)
    }

    /// Brings one file up to date. True when its content changed.
    pub fn refresh_file(&mut self, path: &str) -> rusqlite::Result<bool> {
        let relative = self.relative(path);
        index::refresh_file(&mut self.connection, &self.root, &relative)
    }

    /// A path as the brain keys it: relative to the project, `/` separators, no `./`, no `:line` suffix.
    pub fn relative(&self, path: &str) -> String {
        relative_path(&self.root, path)
    }

    pub fn overview(&self, budget_tokens: usize) -> rusqlite::Result<String> {
        query::overview(&self.connection, budget_tokens)
    }

    /// Where something is. When the words name one or two definitions (three at most in all), their code
    /// comes with the answer, so one call does the work of brain_find, brain_file and brain_code.
    pub fn find(&mut self, words: &str, limit: usize) -> rusqlite::Result<String> {
        let mut out = query::find(&self.connection, words, limit)?;
        let names = query::exact_names(&self.connection, words)?;
        let total: usize = names.iter().map(|(_, count)| count).sum();
        if !names.is_empty() && names.len() <= 2 && total <= INLINE_DEFINITIONS {
            out.push_str("\n\nCode (no need for brain_code or to read these lines again):");
            for (name, _) in names {
                out.push('\n');
                out.push_str(&self.code(None, &name)?);
            }
        }
        Ok(out)
    }

    /// One file's (or folder's, or package's) card. The file is re-read first if it changed on disk.
    pub fn file(&mut self, path: &str) -> rusqlite::Result<Option<String>> {
        let relative = self.relative(path);
        if !relative.is_empty() && self.root.join(&relative).is_file() {
            index::refresh_file(&mut self.connection, &self.root, &relative)?;
        }
        query::file_card(&self.connection, &relative)
    }

    /// The source of one definition (with its doc comment), anywhere or inside `path`.
    pub fn code(&mut self, path: Option<&str>, name: &str) -> rusqlite::Result<String> {
        let relative = path.map(|path| self.relative(path)).filter(|relative| !relative.is_empty());
        let files: Vec<String> = match &relative {
            Some(relative) => vec![relative.clone()],
            None => {
                let mut statement = self.connection.prepare_cached("select distinct n.key from symbols s join nodes n on n.id = s.node where s.name = ?1 collate nocase limit 4")?;
                let keys = statement.query_map([name.trim().rsplit("::").next().unwrap_or_default().trim_end_matches("()")], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
                keys
            }
        };
        for file in files.iter().filter(|file| self.root.join(file).is_file()) {
            index::refresh_file(&mut self.connection, &self.root, file)?;
        }
        query::code(&self.connection, &self.root, relative.as_deref(), name)
    }

    pub fn related(&self, path: &str, limit: usize) -> rusqlite::Result<Option<String>> {
        query::related(&self.connection, &self.relative(path), limit)
    }

    pub fn history(&self, path: Option<&str>, limit: usize) -> rusqlite::Result<String> {
        let relative = path.map(|path| self.relative(path));
        query::history(&self.connection, relative.as_deref(), limit)
    }

    /// Every file with its size, purpose and the last day's activity, for the Brain tab.
    pub fn map_files(&self) -> rusqlite::Result<Vec<map::MapFile>> {
        map::files(&self.connection, store::now_millis())
    }

    /// The newest agent actions, newest first.
    pub fn live(&self, limit: usize) -> rusqlite::Result<Vec<map::LiveEvent>> {
        map::live(&self.connection, limit)
    }

    /// Links between files (imports, changes together), for the Brain tab's graph.
    pub fn map_links(&self) -> rusqlite::Result<Vec<map::MapLink>> {
        map::links(&self.connection)
    }

    /// Saves what an agent learned about a file, folder or package (`purpose`, `notes` or `gotchas`).
    /// Err holds a message for the agent when the path or field is wrong.
    pub fn note(&mut self, path: &str, field: &str, text: &str, author: &str) -> rusqlite::Result<Result<String, String>> {
        let relative = self.relative(path);
        if !relative.is_empty() && self.root.join(&relative).is_file() {
            index::refresh_file(&mut self.connection, &self.root, &relative)?;
        }
        query::note(&self.connection, &relative, field, text, author)
    }

    /// One agent action on a file: `read`, `reread` or `edit`. An edit re-reads the file first.
    pub fn record(&mut self, thread: &str, agent: &str, kind: &str, path: &str) -> rusqlite::Result<bool> {
        let relative = self.relative(path);
        if kind == "edit" {
            index::refresh_file(&mut self.connection, &self.root, &relative)?;
        }
        query::record(&self.connection, thread, agent, kind, &relative)
    }
}

/// `F:\proj\src\a.rs:12`, `./src/a.rs` and `src\a.rs` all become `src/a.rs` for a project at `F:\proj`.
pub fn relative_path(root: &Path, path: &str) -> String {
    let mut cleaned = path.trim().trim_matches(['"', '\'', '`']).replace('\\', "/");
    if let Some((head, tail)) = cleaned.rsplit_once(':') {
        if !tail.is_empty() && tail.chars().all(|character| character.is_ascii_digit() || character == '-') && head.len() > 2 {
            cleaned = head.to_string();
        }
    }
    let root_text = root.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string();
    let inside = cleaned.get(..root_text.len()).is_some_and(|head| head.eq_ignore_ascii_case(&root_text)) && (cleaned.len() == root_text.len() || cleaned[root_text.len()..].starts_with('/'));
    let rest = if inside { &cleaned[root_text.len()..] } else { cleaned.as_str() };
    rest.trim_start_matches("./").trim_start_matches('/').trim_end_matches('/').to_string()
}

#[cfg(test)]
mod tests;
