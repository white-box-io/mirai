use super::*;

impl Default for EditorPane {
    fn default() -> Self {
        Self::new()
    }
}

pub(super) fn move_server_document(file: &mut OpenFile, new_path: PathBuf, cx: &App) {
    if let Some(server) = &file.server {
        server.client.close_document(&file.path);
        server.client.open_document(&new_path, server.language_id, &file.editor.read(cx).value());
    }
    *file.server_path.borrow_mut() = new_path.clone();
    file.path = new_path;
}

/// Above these sizes the per-edit extras would make typing lag.
pub(super) const HEAVY_LINES: usize = 20_000;
pub(super) const HEAVY_BYTES: usize = 2 * 1024 * 1024;

pub(super) fn is_heavy(text: &str) -> bool {
    text.len() > HEAVY_BYTES || text.lines().count() > HEAVY_LINES
}

/// A text file read from disk, with what the tab needs to know about it. Slow work: call it off the UI thread.
pub(super) struct LoadedFile {
    pub text: String,
    pub encoding: TextEncoding,
    pub size: u64,
    /// Taken before the read, so a change made while reading shows up as a change later.
    pub modified: Option<std::time::SystemTime>,
}

pub(super) enum TabLoad {
    Text(LoadedFile),
    Binary,
}

pub(super) fn load_tab_file(path: &Path) -> Result<TabLoad, String> {
    let metadata = std::fs::metadata(path).map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let size = metadata.len();
    if size > HARD_FILE_LIMIT {
        // Check the header first: large binary files open in the paged hex viewer without reading everything.
        use std::io::Read as _;
        let mut head = Vec::new();
        let file = std::fs::File::open(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
        file.take(4096).read_to_end(&mut head).map_err(|error| format!("could not read {}: {error}", path.display()))?;
        if text_encoding::decode(head).is_none() {
            return Ok(TabLoad::Binary);
        }
        return Err(format!("{} is larger than {} MB, not opened", path.display(), HARD_FILE_LIMIT / (1024 * 1024)));
    }
    let bytes = std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    match text_encoding::decode(bytes) {
        Some((text, encoding)) => Ok(TabLoad::Text(LoadedFile { text, encoding, size, modified: metadata.modified().ok() })),
        None => Ok(TabLoad::Binary),
    }
}

pub(super) fn load_text_file(path: &Path) -> Result<LoadedFile, String> {
    let metadata = std::fs::metadata(path).map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let size = metadata.len();
    if size > HARD_FILE_LIMIT {
        return Err(format!("{} is larger than {} MB, not opened", path.display(), HARD_FILE_LIMIT / (1024 * 1024)));
    }
    let bytes = std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    match text_encoding::decode(bytes) {
        Some((text, encoding)) => Ok(LoadedFile { text, encoding, size, modified: metadata.modified().ok() }),
        None => Err(format!("{} is a binary file, not opened", path.display())),
    }
}


/// The current line up to the cursor, and that line's leading whitespace.
pub(super) fn line_before_cursor(rope: &ropey::Rope, cursor: usize) -> (String, String) {
    let line = rope.byte_to_line_idx(cursor, ropey::LineType::LF);
    let line_start = rope.line_to_byte_idx(line, ropey::LineType::LF);
    let before = rope.slice(line_start..cursor).to_string();
    let indent: String = before.chars().take_while(|character| *character == ' ' || *character == '\t').collect();
    (before, indent)
}
