use super::*;

pub(crate) enum UploadObserved {
    File { path: PathBuf, uploaded: bool, note: String },
    Finished { uploaded: usize, problems: usize },
}

pub(crate) type UploadObserver = std::rc::Rc<dyn Fn(UploadObserved, &mut App)>;

pub(super) enum UploadEvent {
    File(office::remote::UploadResult),
    Failed(String),
}

pub(super) fn upload_groups(mode: UploadMode, connection: &Connection) -> anyhow::Result<Vec<UploadGroup>> {
    let groups = match mode {
        UploadMode::Queued => hub::upload_groups(&[], &connection.local_root),
        UploadMode::ServerCompare => {
            let differing = office::upload_list::compare_whole_project(connection)?.iter().map(|check| connection.local_path(&check.file)).collect();
            let files = office::upload_list::without_kept_local(connection, differing);
            if files.is_empty() { Vec::new() } else { vec![("Differs from the server".to_string(), files)] }
        }
    };
    Ok(groups.into_iter().map(|(title, files)| UploadGroup { title, files }).collect())
}

/// A text file for comparing; files over the editor's size limit are refused, as the diff aligns every line.
pub(super) fn read_capped(path: &Path) -> Result<String, String> {
    let name = file_name(path);
    let size = std::fs::metadata(path).map_err(|error| format!("{name}: {error}"))?.len();
    if size > editor_pane::MAX_FILE_BYTES {
        return Err(format!("{name} is larger than {} MB", editor_pane::MAX_FILE_BYTES / (1024 * 1024)));
    }
    std::fs::read_to_string(path).map_err(|error| format!("{name}: {error}"))
}

pub(super) fn compare_with_server(connection: &Connection, file: &str) -> anyhow::Result<Vec<office::side_by_side::SideRow>> {
    let server_text = office::remote::server_text(connection, file)?;
    let local_path = connection.local_path(file);
    let local_text = if Path::new(&local_path).exists() { read_capped(Path::new(&local_path)).map_err(anyhow::Error::msg)? } else { String::new() };
    Ok(office::side_by_side::align_lines(&server_text, &local_text))
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Recursively collects all files (not directories) under a folder.
pub(super) fn collect_files_in_folder(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.extend(collect_files_in_folder(&path));
            } else if path.is_file() {
                files.push(path);
            }
        }
    }
    files
}
