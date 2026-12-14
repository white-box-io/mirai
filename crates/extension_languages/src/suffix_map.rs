//! File suffix or file name to the registry name of an extension language.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, RwLock};

static SUFFIX_TO_LANGUAGE: LazyLock<RwLock<HashMap<String, String>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

pub fn register_suffix(suffix: &str, language_name: &str) {
    let key = suffix.trim_start_matches('.').to_lowercase();
    if let Ok(mut map) = SUFFIX_TO_LANGUAGE.write() {
        map.entry(key).or_insert_with(|| language_name.to_string());
    }
}

/// Registry name of the extension language for `path`, if any extension claims it.
pub fn language_name_for_path(path: &Path) -> Option<String> {
    let map = SUFFIX_TO_LANGUAGE.read().ok()?;
    let file_name = path.file_name()?.to_string_lossy().to_lowercase();
    if let Some(name) = map.get(&file_name) {
        return Some(name.clone());
    }
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    map.get(&extension).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn finds_language_by_extension_and_file_name() {
        register_suffix(".testlang", "testlang");
        register_suffix("TestFile", "testfile");
        assert_eq!(
            language_name_for_path(Path::new("a/b/main.TESTLANG")),
            Some("testlang".into())
        );
        assert_eq!(
            language_name_for_path(Path::new("dir/testfile")),
            Some("testfile".into())
        );
        assert_eq!(language_name_for_path(Path::new("x.unknownext")), None);
    }
}
