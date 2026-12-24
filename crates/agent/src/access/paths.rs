//! Whether a path lies inside a folder, worked out from the text alone (the disk is never touched).

pub(super) fn is_inside(path: &str, root: &str) -> bool {
    let (Some(path), Some(root)) = (folders_of(path), folders_of(root)) else { return false };
    path.len() > root.len() && path.starts_with(&root)
}

/// The folders of an absolute path with `.` and `..` resolved; None for a relative or doubtful path.
fn folders_of(path: &str) -> Option<Vec<String>> {
    let path = if cfg!(windows) { path.replace('\\', "/").to_lowercase() } else { path.to_string() };
    let path = path.strip_prefix("//?/").unwrap_or(&path);
    let bytes = path.as_bytes();
    let has_drive = bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
    let (anchor, rest) = if has_drive {
        (&path[..2], &path[3..])
    } else if let Some(share) = path.strip_prefix("//") {
        ("//", share)
    } else {
        ("/", path.strip_prefix('/')?)
    };
    let mut folders = vec![anchor.to_string()];
    for name in rest.split('/') {
        match name {
            "" | "." => {}
            ".." => {
                if folders.len() == 1 {
                    return None;
                }
                folders.pop();
            }
            // Windows drops trailing dots and spaces and reads `:` as a stream, so such names can lie.
            _ if cfg!(windows) && (name.ends_with('.') || name.ends_with(' ') || name.contains(':')) => return None,
            _ => folders.push(name.to_string()),
        }
    }
    Some(folders)
}
