//! "Reopen with encoding" and "Save with encoding" for the shown file, with VS Code's list of encodings.

use super::*;

/// An encoding the user can pick: its VS Code id and the name shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodingChoice {
    pub id: &'static str,
    pub label: &'static str,
    /// Only for saving (UTF-8 with BOM reads as UTF-8).
    pub save_only: bool,
}

/// Every encoding Mirai can read or write, in VS Code's order.
pub fn encoding_choices() -> Vec<EncodingChoice> {
    TextEncoding::all().iter().map(|entry| EncodingChoice { id: entry.id, label: entry.label_long, save_only: entry.encode_only }).collect()
}

fn encoding_for(id: &str) -> Option<TextEncoding> {
    let entry = TextEncoding::all().iter().find(|entry| entry.id == id)?;
    Some(TextEncoding { id: entry.id, bom: text_encoding::has_bom(entry.id) })
}

impl EditorPane {
    /// The shown file's encoding id, when a file is shown.
    pub fn active_encoding_id(&self) -> Option<&'static str> {
        let file = self.files.get(self.active).filter(|file| !file.read_only)?;
        Some(if file.encoding.id == TextEncoding::UTF8.id && file.encoding.bom { TextEncoding::UTF8_BOM.id } else { file.encoding.id })
    }

    /// Reads the shown file again as `id`; refused while it has unsaved changes.
    pub fn reopen_with_encoding(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let encoding = encoding_for(id).ok_or_else(|| format!("Mirai doesn't know the encoding {id}"))?;
        let Some(file) = self.files.get_mut(self.active).filter(|file| !file.read_only && !file.large_readonly) else {
            return Err("Open a file first".to_string());
        };
        if file.dirty {
            return Err("Save or undo your changes before reopening the file with another encoding".to_string());
        }
        let bytes = std::fs::read(&file.path).map_err(|error| format!("could not read {}: {error}", file.path.display()))?;
        let mut text = text_encoding::decode_as(&bytes, encoding.id);
        if let Some(rest) = text.strip_prefix('\u{feff}') {
            text = rest.to_string();
        }
        file.encoding = encoding;
        file.saved_text = if file.very_large { String::new() } else { text.clone() };
        file.dirty = false;
        file.revision += 1;
        file.seen_modified = modified_time(&file.path);
        file.editor.update(cx, |editor, cx| editor.set_value(text, window, cx));
        if let Some(server) = &file.server {
            server.client.sync_document(&file.path, &file.saved_text);
        }
        let editor_id = file.editor.entity_id();
        self.color_brackets(editor_id, cx);
        self.notify_if_status_changed(cx);
        cx.notify();
        Ok(())
    }

    /// Writes the shown file in `id` from now on, and saves it now.
    pub fn save_with_encoding(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<Option<PathBuf>, String> {
        let encoding = encoding_for(id).ok_or_else(|| format!("Mirai doesn't know the encoding {id}"))?;
        let Some(file) = self.files.get_mut(self.active).filter(|file| !file.read_only) else { return Ok(None) };
        let before = file.encoding;
        file.encoding = encoding;
        let saved = self.save_active(window, cx);
        if saved.is_err()
            && let Some(file) = self.files.get_mut(self.active)
        {
            file.encoding = before;
        }
        self.notify_if_status_changed(cx);
        saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_choices_name_their_encodings() {
        let choices = encoding_choices();
        assert_eq!(choices[0].id, "utf8");
        assert!(choices.iter().any(|choice| choice.id == "utf8bom" && choice.save_only));
        assert!(choices.iter().any(|choice| choice.id == "shiftjis"));
        assert_eq!(encoding_for("utf8bom"), Some(TextEncoding::UTF8_BOM));
        assert_eq!(encoding_for("nope"), None);
    }
}
