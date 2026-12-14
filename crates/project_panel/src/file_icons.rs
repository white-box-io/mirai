use gpui_kit::*;
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{LazyLock, Once};

const SETI_FONT: &[u8] = include_bytes!("../../../assets/fonts/seti.ttf");
const SETI_THEME_JSON: &str = include_str!("../../../assets/icon_themes/seti.json");
const FALLBACK_GLYPH: char = ' ';
const FALLBACK_COLOR: u32 = 0x8a8a8a;
const LANGUAGE_BY_EXTENSION: &[(&str, &str)] = &[
    ("rs", "rust"),
    ("ts", "typescript"),
    ("tsx", "typescriptreact"),
    ("js", "javascript"),
    ("json", "json"),
    ("md", "markdown"),
    ("py", "python"),
    ("html", "html"),
    ("css", "css"),
    ("php", "php"),
    ("java", "java"),
    ("go", "go"),
    ("toml", "toml"),
    ("yaml", "yaml"),
    ("yml", "yaml"),
    ("sh", "shellscript"),
    ("ps1", "powershell"),
    ("c", "c"),
    ("cpp", "cpp"),
    ("cs", "csharp"),
    ("xml", "xml"),
    ("sql", "sql"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FileIcon {
    pub glyph: char,
    pub color: u32,
}

#[derive(Deserialize)]
struct IconTheme {
    #[serde(rename = "iconDefinitions")]
    icon_definitions: HashMap<String, IconDefinition>,
    file: String,
    #[serde(rename = "fileExtensions", default)]
    file_extensions: HashMap<String, String>,
    #[serde(rename = "fileNames", default)]
    file_names: HashMap<String, String>,
    #[serde(rename = "languageIds", default)]
    language_ids: HashMap<String, String>,
}

#[derive(Deserialize)]
struct IconDefinition {
    #[serde(rename = "char")]
    code: String,
    color: String,
}

static THEME: LazyLock<Option<IconTheme>> = LazyLock::new(|| serde_json::from_str(SETI_THEME_JSON).ok());

pub(crate) fn icon_for_file(file_name: &str) -> FileIcon {
    let Some(theme) = THEME.as_ref() else {
        return fallback_icon();
    };
    let lower_name = file_name.to_lowercase();
    let definition_name = definition_name_for(theme, &lower_name);
    definition_icon(theme, definition_name)
        .or_else(|| definition_icon(theme, &theme.file))
        .unwrap_or_else(fallback_icon)
}

fn definition_name_for<'a>(theme: &'a IconTheme, lower_name: &str) -> &'a str {
    theme
        .file_names
        .get(lower_name)
        .or_else(|| extension_suffixes(lower_name).find_map(|suffix| theme.file_extensions.get(suffix)))
        .or_else(|| language_definition_name(theme, lower_name))
        .map(String::as_str)
        .unwrap_or(theme.file.as_str())
}

fn extension_suffixes(lower_name: &str) -> impl Iterator<Item = &str> {
    lower_name
        .match_indices('.')
        .map(move |(index, _)| &lower_name[index + 1..])
        .filter(|suffix| !suffix.is_empty())
}

fn language_definition_name<'a>(theme: &'a IconTheme, lower_name: &str) -> Option<&'a String> {
    let (_, extension) = lower_name.rsplit_once('.')?;
    let (_, language) = LANGUAGE_BY_EXTENSION.iter().find(|(known, _)| *known == extension)?;
    theme.language_ids.get(*language)
}

fn definition_icon(theme: &IconTheme, definition_name: &str) -> Option<FileIcon> {
    let definition = theme.icon_definitions.get(definition_name)?;
    Some(FileIcon {
        glyph: parse_glyph(&definition.code)?,
        color: parse_color(&definition.color)?,
    })
}

fn parse_glyph(code: &str) -> Option<char> {
    u32::from_str_radix(code, 16).ok().and_then(char::from_u32)
}

fn parse_color(hex_color: &str) -> Option<u32> {
    let digits = hex_color.strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

fn fallback_icon() -> FileIcon {
    FileIcon {
        glyph: FALLBACK_GLYPH,
        color: FALLBACK_COLOR,
    }
}

pub(crate) fn register_icon_font(cx: &mut App) {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| {
        if let Err(error) = cx.text_system().add_fonts(vec![Cow::Borrowed(SETI_FONT)]) {
            eprintln!("seti icon font failed to load: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_icon() -> FileIcon {
        let theme = THEME.as_ref().expect("seti theme parses");
        definition_icon(theme, &theme.file).expect("default file icon exists")
    }

    #[::core::prelude::v1::test]
    fn common_files_get_their_own_icon() {
        let fallback = default_icon();
        for name in ["Cargo.toml", "main.rs", "index.tsx", "README.md"] {
            assert_ne!(icon_for_file(name), fallback, "{name}");
        }
    }

    #[::core::prelude::v1::test]
    fn unknown_extension_gets_default_icon() {
        assert_eq!(icon_for_file("unknown.zzz"), default_icon());
    }

    #[::core::prelude::v1::test]
    fn upper_case_extension_matches_lower_case() {
        assert_eq!(icon_for_file("UPPER.RS"), icon_for_file("main.rs"));
    }
}
