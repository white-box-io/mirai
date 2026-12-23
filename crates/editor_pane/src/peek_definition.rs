//! Peek Definition (Alt+F12, as in VS Code): the code where the symbol under the caret is defined shows in the
//! panel at the bottom of the editor, indent kept, without leaving the file. A click on a line opens it there.
//! Peek References is the existing Find All References list (Shift+F12).

use std::path::{Path, PathBuf};

use gpui_kit::*;
use lsp_types::{LocationLink, Position};

use crate::references::{ReferenceList, ReferenceRow, relative_text, split_name};
use crate::{EditorPane, Overlay};

actions!(editor_pane, [PeekDefinition]);

/// Lines shown above the definition, and in all.
const LINES_ABOVE: u32 = 2;
const LINES_SHOWN: u32 = 18;

/// Rows for one definition: its file as a header, then the lines around it from `text`.
pub(crate) fn peek_rows(path: &Path, text: &str, line: u32, root: &Path) -> Vec<ReferenceRow> {
    let (name, folder) = split_name(&relative_text(path, root));
    let first = line.saturating_sub(LINES_ABOVE);
    let mut rows = vec![ReferenceRow::File { name, folder }];
    rows.extend(text.lines().enumerate().skip(first as usize).take(LINES_SHOWN as usize).map(|(index, code)| ReferenceRow::Code {
        path: path.to_path_buf(),
        position: Position::new(index as u32, 0),
        text: code.to_string(),
        focus: index as u32 == line,
    }));
    rows
}

/// Every definition's rows, read from disk (a background thread runs this).
fn rows_for(links: &[LocationLink], root: &Path) -> Vec<ReferenceRow> {
    links
        .iter()
        .take(5)
        .filter_map(|link| {
            let path: PathBuf = lsp_client::uri_to_path(link.target_uri.as_str())?;
            let text = std::fs::read_to_string(&path).ok()?;
            Some(peek_rows(&path, &text, link.target_selection_range.start.line, root))
        })
        .flatten()
        .collect()
}

impl EditorPane {
    pub(crate) fn peek_definition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(request) = self.symbol_request(cx) else {
            self.say("No language server for this file, so there is no definition to peek", cx);
            return;
        };
        let root = self.project_root.clone();
        let word = request.word.clone();
        self.symbol_task = Some(cx.spawn_in(window, async move |this, cx| {
            let rows = cx
                .background_executor()
                .spawn(async move {
                    request.sync();
                    request.client.definition(&request.path, request.position).map(|links| rows_for(&links, &root))
                })
                .await;
            this.update_in(cx, |pane, _, cx| match rows {
                Ok(rows) if !rows.is_empty() => {
                    pane.overlay = Some(Overlay::References(ReferenceList::titled(format!("Definition of {word}"), rows)));
                    cx.notify();
                }
                Ok(_) => pane.say(format!("No definition found for {word}"), cx),
                Err(message) => pane.say(format!("Peek failed: {message}"), cx),
            })
            .ok();
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn shows_the_lines_around_the_definition() {
        let text = "a\nb\nfunction go() {\n    return 1;\n}\n";
        let rows = peek_rows(Path::new("C:/p/src/x.php"), text, 2, Path::new("C:/p"));
        assert!(matches!(&rows[0], ReferenceRow::File { name, folder } if name == "x.php" && folder == "src"));
        let lines: Vec<(u32, bool)> = rows[1..].iter().map(|row| match row {
            ReferenceRow::Code { position, focus, .. } => (position.line, *focus),
            _ => (u32::MAX, false),
        }).collect();
        assert_eq!(lines, vec![(0, false), (1, false), (2, true), (3, false), (4, false)]);
    }
}
