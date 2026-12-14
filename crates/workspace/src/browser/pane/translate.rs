//! "Translate page" in the ⋯ menu. A page script lists the visible text; the texts go to the app's
//! API-key model in batches; each answer is written back into the page. "Show original" puts the text back.

use super::translate_text::{language_or_default, next_language, parse_translations, split_into_batches, translation_prompt};
use super::*;
use crate::window_notices::NoticeExt as _;

const COLLECT_SCRIPT: &str = include_str!("../scripts/translate.js");
const MAX_ANSWER_TOKENS: u32 = 4096;
const NO_MODEL_MESSAGE: &str = "Translate page needs an AI model. Add an API key with models in Settings.";

/// The target language the person chose (English until they change it).
pub(crate) fn translate_language() -> String {
    language_or_default(&agent::store::load_preferences().browser_translate_language).to_string()
}

fn failure_message(error: &str) -> String {
    if error.contains("no API key") { NO_MODEL_MESSAGE.to_string() } else { format!("Translate page failed: {error}") }
}

impl MiraiWindow {
    pub(crate) fn browser_translate_page(&mut self, id: u32) {
        let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.clone()) else { return };
        engine.run_script(&format!("{COLLECT_SCRIPT}\nwindow.__miraiTranslate.collect();"));
    }

    pub(crate) fn browser_show_original(&mut self, id: u32) {
        let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.clone()) else { return };
        engine.run_script("window.__miraiTranslate && window.__miraiTranslate.restore();");
    }

    pub(crate) fn browser_cycle_translate_language(&mut self, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.browser_translate_language = next_language(language_or_default(&preferences.browser_translate_language)).to_string();
        agent::store::save_preferences(&preferences);
        cx.notify();
    }

    /// The page listed its text: translate it batch by batch.
    pub(super) fn on_translate_texts(&mut self, id: u32, message: &Value, cx: &mut Context<Self>) {
        let texts: Vec<String> = message.get("texts").and_then(Value::as_array).map(|texts| texts.iter().filter_map(|text| text.as_str().map(str::to_string)).collect()).unwrap_or_default();
        if texts.is_empty() {
            self.hub.read_notice("Nothing to translate on this page".to_string());
            return;
        }
        let language = translate_language();
        self.hub.read_notice(format!("Translating page to {language}…"));
        let batches = split_into_batches(&texts);
        cx.spawn(async move |this, cx| {
            for batch in batches {
                let prompt_language = language.clone();
                let expected = batch.len();
                let request = cx.background_executor().spawn(async move {
                    let texts: Vec<&str> = batch.iter().map(|(_, text)| text.as_str()).collect();
                    let reply = agent::api_keys::ask(&translation_prompt(&prompt_language, &texts), MAX_ANSWER_TOKENS).map_err(|error| format!("{error:#}"))?;
                    let translated = parse_translations(&reply, expected).ok_or_else(|| "the model's answer could not be read".to_string())?;
                    Ok::<_, String>(batch.iter().map(|(index, _)| *index).zip(translated).collect::<Vec<(usize, String)>>())
                });
                let outcome = request.await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        let keep_going = this.show_translated_batch(id, outcome);
                        cx.notify();
                        keep_going
                    })
                    .unwrap_or(false);
                if !keep_going {
                    return;
                }
            }
            let _ = this.update(cx, |this, _| this.hub.read_notice(format!("Page translated to {language}")));
        })
        .detach();
    }

    /// Writes one batch into the page. False (after a notice) when translating should stop.
    fn show_translated_batch(&mut self, id: u32, outcome: Result<Vec<(usize, String)>, String>) -> bool {
        let pairs = match outcome {
            Ok(pairs) => pairs,
            Err(error) => {
                self.hub.read_notice(failure_message(&error));
                return false;
            }
        };
        let Some(engine) = self.browsers.get(&id).and_then(|browser| browser.engine.clone()) else { return false };
        let pairs_json = serde_json::to_string(&pairs).unwrap_or_default();
        engine.run_script(&format!("window.__miraiTranslate && window.__miraiTranslate.apply({pairs_json});"));
        true
    }
}

/// Menu label for the language row.
pub(crate) fn language_menu_label() -> String {
    format!("Translate to: {}  (click to change)", translate_language())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn missing_key_gives_the_clear_message() {
        assert_eq!(failure_message("no API key saved: add one in Settings"), NO_MODEL_MESSAGE);
        assert!(failure_message("timeout").starts_with("Translate page failed"));
    }
}
