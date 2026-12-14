use crate::loader::IconTheme;
use crate::schema::CollapsedExpandedIcons;

const DEFAULT_ICON_KEY: &str = "default";

impl IconTheme {
    pub fn file_icon(&self, file_name: &str) -> Option<String> {
        let key = self.file_type_key(file_name).unwrap_or(DEFAULT_ICON_KEY);
        self.icon_for_key(key)
            .or_else(|| self.icon_for_key(DEFAULT_ICON_KEY))
            .map(|relative_path| self.disk_reference(relative_path))
    }

    pub fn folder_icon(&self, folder_name: &str, open: bool) -> Option<String> {
        self.definition
            .named_directory_icons
            .get(folder_name)
            .and_then(|icons| pick_state(icons, open))
            .or_else(|| pick_state(&self.definition.directory_icons, open))
            .map(|relative_path| self.disk_reference(relative_path))
    }

    pub fn chevron(&self, open: bool) -> Option<String> {
        pick_state(&self.definition.chevron_icons, open)
            .map(|relative_path| self.disk_reference(relative_path))
    }

    fn file_type_key(&self, file_name: &str) -> Option<&str> {
        if let Some(key) = self.key_for_association(file_name) {
            return Some(key);
        }
        let first_prefix = file_name.split_once('.').map(|(prefix, _)| prefix);
        let mut remaining = file_name;
        while let Some((_, suffix)) = remaining.split_once('.') {
            if let Some(key) = self.key_for_association(suffix) {
                return Some(key);
            }
            remaining = suffix;
        }
        first_prefix.and_then(|prefix| self.key_for_association(prefix))
    }

    fn key_for_association(&self, association: &str) -> Option<&str> {
        self.definition
            .file_stems
            .get(association)
            .or_else(|| self.definition.file_suffixes.get(association))
            .map(String::as_str)
    }

    fn icon_for_key(&self, key: &str) -> Option<&str> {
        self.definition
            .file_icons
            .get(key)
            .map(|definition| definition.path.as_str())
    }

    fn disk_reference(&self, relative_path: &str) -> String {
        let clean_path = relative_path.strip_prefix("./").unwrap_or(relative_path);
        let absolute_path = clean_path
            .split('/')
            .fold(self.root.clone(), |path, part| path.join(part));
        format!("disk:{}", absolute_path.display())
    }
}

fn pick_state(icons: &CollapsedExpandedIcons, open: bool) -> Option<&str> {
    if open {
        icons.expanded.as_deref()
    } else {
        icons.collapsed.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;
    use std::path::{Path, PathBuf};

    use crate::loader::{IconTheme, load_icon_themes};

    type TestResult = Result<(), Box<dyn Error>>;

    const DEMO_FAMILY: &str = r#"{
        "name": "Demo",
        "author": "test",
        "themes": [{
            "name": "Demo Dark",
            "appearance": "dark",
            "directory_icons": {"collapsed": "./icons/folder.svg", "expanded": "./icons/folder_open.svg"},
            "named_directory_icons": {"src": {"collapsed": "./icons/src.svg", "expanded": "./icons/src_open.svg"}},
            "chevron_icons": {"collapsed": "./icons/chevron_right.svg", "expanded": "./icons/chevron_down.svg"},
            "file_stems": {"Dockerfile": "docker"},
            "file_suffixes": {"rs": "rust", "toml": "toml", "d.ts": "typescript_def"},
            "file_icons": {
                "default": {"path": "./icons/file.svg"},
                "rust": {"path": "./icons/rust.svg"},
                "toml": {"path": "./icons/toml.svg"},
                "docker": {"path": "./icons/docker.svg"},
                "typescript_def": {"path": "./icons/ts_def.svg"}
            }
        }]
    }"#;

    fn fixture_root(test_name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "icon_theme_{}_{test_name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        root
    }

    fn write_family(extensions_root: &Path, extension: &str, file_name: &str, json: &str) -> TestResult {
        let icon_themes_dir = extensions_root.join(extension).join("icon_themes");
        fs::create_dir_all(&icon_themes_dir)?;
        fs::write(icon_themes_dir.join(file_name), json)?;
        Ok(())
    }

    fn demo_theme(test_name: &str) -> Result<(PathBuf, IconTheme), Box<dyn Error>> {
        let root = fixture_root(test_name);
        write_family(&root, "demo", "demo.json", DEMO_FAMILY)?;
        let theme = load_icon_themes(&root)
            .into_iter()
            .next()
            .ok_or("no theme loaded")?;
        Ok((root.join("demo"), theme))
    }

    fn expected(extension_dir: &Path, parts: &[&str]) -> String {
        let path = parts
            .iter()
            .fold(extension_dir.to_path_buf(), |path, part| path.join(part));
        format!("disk:{}", path.display())
    }

    #[::core::prelude::v1::test]
    fn test_rust_extension_uses_rust_icon() -> TestResult {
        let (dir, theme) = demo_theme("rust")?;
        assert_eq!(theme.file_icon("main.rs"), Some(expected(&dir, &["icons", "rust.svg"])));
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn test_name_with_plain_suffix_uses_suffix_icon() -> TestResult {
        let (dir, theme) = demo_theme("toml")?;
        assert_eq!(theme.file_icon("Cargo.toml"), Some(expected(&dir, &["icons", "toml.svg"])));
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn test_stem_matches_whole_name_and_first_prefix() -> TestResult {
        let (dir, theme) = demo_theme("stem")?;
        let docker = expected(&dir, &["icons", "docker.svg"]);
        assert_eq!(theme.file_icon("Dockerfile"), Some(docker.clone()));
        assert_eq!(theme.file_icon("Dockerfile.prod"), Some(docker));
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn test_dotted_suffix_beats_plain_suffix() -> TestResult {
        let (dir, theme) = demo_theme("dotted")?;
        assert_eq!(theme.file_icon("types.d.ts"), Some(expected(&dir, &["icons", "ts_def.svg"])));
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn test_unknown_file_uses_default_icon() -> TestResult {
        let (dir, theme) = demo_theme("default")?;
        assert_eq!(theme.file_icon("notes.xyz"), Some(expected(&dir, &["icons", "file.svg"])));
        assert_eq!(theme.file_icon("LICENSE"), Some(expected(&dir, &["icons", "file.svg"])));
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn test_named_folder_uses_own_icon_then_generic() -> TestResult {
        let (dir, theme) = demo_theme("folder")?;
        assert_eq!(theme.folder_icon("src", false), Some(expected(&dir, &["icons", "src.svg"])));
        assert_eq!(theme.folder_icon("src", true), Some(expected(&dir, &["icons", "src_open.svg"])));
        assert_eq!(theme.folder_icon("lib", true), Some(expected(&dir, &["icons", "folder_open.svg"])));
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn test_chevron_follows_open_state() -> TestResult {
        let (dir, theme) = demo_theme("chevron")?;
        assert_eq!(theme.chevron(false), Some(expected(&dir, &["icons", "chevron_right.svg"])));
        assert_eq!(theme.chevron(true), Some(expected(&dir, &["icons", "chevron_down.svg"])));
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn test_appearance_sets_dark_flag() -> TestResult {
        let (_, theme) = demo_theme("dark")?;
        assert!(theme.dark);
        assert_eq!(theme.name, "Demo Dark");
        Ok(())
    }

    #[::core::prelude::v1::test]
    fn test_bad_json_file_is_skipped() -> TestResult {
        let root = fixture_root("bad");
        write_family(&root, "demo", "demo.json", DEMO_FAMILY)?;
        write_family(&root, "broken", "broken.json", "{ not json")?;
        let themes = load_icon_themes(&root);
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].name, "Demo Dark");
        Ok(())
    }
}
