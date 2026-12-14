//! The pure parts of "Translate page": the language list, splitting page text into batches,
//! the model prompt, and reading the model's answer.

pub(super) const LANGUAGES: [&str; 13] = ["English", "Spanish", "French", "German", "Portuguese", "Italian", "Hindi", "Bengali", "Japanese", "Korean", "Chinese", "Arabic", "Russian"];
pub(super) const DEFAULT_LANGUAGE: &str = "English";
const MAX_BATCH_ITEMS: usize = 40;
const MAX_BATCH_CHARS: usize = 3000;

/// The saved language, or English when none is saved.
pub(super) fn language_or_default(saved: &str) -> &str {
    if saved.trim().is_empty() { DEFAULT_LANGUAGE } else { saved }
}

pub(super) fn next_language(current: &str) -> &'static str {
    let position = LANGUAGES.iter().position(|language| *language == current);
    LANGUAGES[position.map_or(0, |index| (index + 1) % LANGUAGES.len())]
}

/// Splits the texts into runs of (page index, text), each run small enough for one model call.
pub(super) fn split_into_batches(texts: &[String]) -> Vec<Vec<(usize, String)>> {
    let mut batches: Vec<Vec<(usize, String)>> = Vec::new();
    let mut chars_in_batch = 0;
    for (index, text) in texts.iter().enumerate() {
        let length = text.chars().count();
        let batch_is_full = batches.last().is_none_or(|batch| batch.len() >= MAX_BATCH_ITEMS || chars_in_batch + length > MAX_BATCH_CHARS);
        if batch_is_full {
            batches.push(Vec::new());
            chars_in_batch = 0;
        }
        if let Some(batch) = batches.last_mut() {
            batch.push((index, text.clone()));
        }
        chars_in_batch += length;
    }
    batches
}

pub(super) fn translation_prompt(language: &str, texts: &[&str]) -> String {
    let list = serde_json::to_string(texts).unwrap_or_default();
    format!(
        "Translate every string in this JSON array into {language}. Reply with only a JSON array of strings: the same length, the same order, no commentary, no code fence. Keep numbers, URLs, code, and brand names as they are. If a string is already in {language}, return it unchanged.\n{list}"
    )
}

/// The translated strings from the model's reply; None unless there are exactly `expected` of them.
pub(super) fn parse_translations(reply: &str, expected: usize) -> Option<Vec<String>> {
    let start = reply.find('[')?;
    let end = reply.rfind(']')?;
    if end < start {
        return None;
    }
    let translated: Vec<String> = serde_json::from_str(&reply[start..=end]).ok()?;
    (translated.len() == expected).then_some(translated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn empty_saved_language_means_english() {
        assert_eq!(language_or_default(""), "English");
        assert_eq!(language_or_default("French"), "French");
    }

    #[::core::prelude::v1::test]
    fn languages_cycle_and_wrap() {
        assert_eq!(next_language("English"), "Spanish");
        assert_eq!(next_language("Russian"), "English");
        assert_eq!(next_language("Klingon"), "English");
    }

    #[::core::prelude::v1::test]
    fn batches_respect_item_and_size_limits() {
        let many: Vec<String> = (0..100).map(|number| number.to_string()).collect();
        let batches = split_into_batches(&many);
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[1][0].0, 40);
        let long = vec!["a".repeat(2000), "b".repeat(2000)];
        assert_eq!(split_into_batches(&long).len(), 2);
        assert!(split_into_batches(&[]).is_empty());
    }

    #[::core::prelude::v1::test]
    fn reply_with_fence_and_chatter_is_read() {
        let reply = "Here you go:\n```json\n[\"Hola\", \"Adios\"]\n```";
        assert_eq!(parse_translations(reply, 2), Some(vec!["Hola".to_string(), "Adios".to_string()]));
    }

    #[::core::prelude::v1::test]
    fn wrong_count_or_garbage_is_refused() {
        assert_eq!(parse_translations("[\"one\"]", 2), None);
        assert_eq!(parse_translations("no json here", 1), None);
        assert_eq!(parse_translations("] [", 1), None);
    }

    #[::core::prelude::v1::test]
    fn prompt_carries_language_and_texts() {
        let prompt = translation_prompt("French", &["Hello \"you\""]);
        assert!(prompt.contains("into French"));
        assert!(prompt.contains("[\"Hello \\\"you\\\"\"]"));
    }
}
