//! The last colours picked with the Colour picker, newest first. Saved in `~/.mirai/browser_colours.json`.

use std::path::PathBuf;

const MAX_RECENT: usize = 8;

fn colours_file() -> PathBuf {
    paths::mirai_dir().join("browser_colours.json")
}

/// "#RGB" or "#RRGGBB" in any case, as lowercase "#rrggbb". None for anything else.
pub(crate) fn normalise_hex(text: &str) -> Option<String> {
    let digits = text.trim().strip_prefix('#')?;
    if !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        6 => Some(format!("#{}", digits.to_ascii_lowercase())),
        3 => Some(format!("#{}", digits.chars().flat_map(|digit| [digit, digit]).collect::<String>().to_ascii_lowercase())),
        _ => None,
    }
}

/// `colour` moved to the front, duplicates dropped, at most eight kept.
pub(crate) fn with_colour_first(recent: &[String], colour: &str) -> Vec<String> {
    let mut updated = vec![colour.to_string()];
    updated.extend(recent.iter().filter(|existing| existing.as_str() != colour).cloned());
    updated.truncate(MAX_RECENT);
    updated
}

pub(crate) fn load_recent_colours() -> Vec<String> {
    paths::safe_file::read_or_quarantine(&colours_file(), |text| serde_json::from_str::<Vec<String>>(text).ok()).unwrap_or_default()
}

pub(crate) fn remember_colour(colour: &str) {
    let updated = with_colour_first(&load_recent_colours(), colour);
    let Ok(text) = serde_json::to_string_pretty(&updated) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&colours_file(), text.as_bytes()) {
        eprintln!("could not save recent colours: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn hex_is_normalised() {
        assert_eq!(normalise_hex("#ABC"), Some("#aabbcc".to_string()));
        assert_eq!(normalise_hex(" #1F2428 "), Some("#1f2428".to_string()));
        assert_eq!(normalise_hex("1f2428"), None);
        assert_eq!(normalise_hex("#12345"), None);
        assert_eq!(normalise_hex("#gggggg"), None);
    }

    #[::core::prelude::v1::test]
    fn newest_colour_goes_first_without_duplicates() {
        let recent = vec!["#111111".to_string(), "#222222".to_string()];
        assert_eq!(with_colour_first(&recent, "#222222"), vec!["#222222", "#111111"]);
    }

    #[::core::prelude::v1::test]
    fn only_eight_colours_are_kept() {
        let recent: Vec<String> = (0..8).map(|number| format!("#00000{number}")).collect();
        let updated = with_colour_first(&recent, "#ffffff");
        assert_eq!(updated.len(), 8);
        assert_eq!(updated[0], "#ffffff");
        assert!(!updated.contains(&"#000007".to_string()));
    }
}
