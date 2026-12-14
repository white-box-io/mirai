use std::path::Path;

use ignore::overrides::OverrideBuilder;
use ignore::{DirEntry, Walk, WalkBuilder};

const SKIPPED_FOLDERS: [&str; 3] = [".git", "target", "node_modules"];

pub fn build_walker(root: &Path, glob: Option<&str>) -> Result<Walk, String> {
    let mut builder = WalkBuilder::new(root);
    builder.require_git(false).filter_entry(is_not_skipped_folder);
    if let Some(pattern) = glob {
        let mut overrides = OverrideBuilder::new(root);
        overrides.add(pattern).map_err(|error| format!("bad glob '{pattern}': {error}"))?;
        let built = overrides.build().map_err(|error| format!("bad glob '{pattern}': {error}"))?;
        builder.overrides(built);
    }
    Ok(builder.build())
}

fn is_not_skipped_folder(entry: &DirEntry) -> bool {
    let is_folder = entry.file_type().is_some_and(|file_type| file_type.is_dir());
    if !is_folder || entry.depth() == 0 {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    !SKIPPED_FOLDERS.contains(&name.as_ref())
}
