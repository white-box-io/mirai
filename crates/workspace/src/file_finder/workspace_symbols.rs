//! The "#" mode of the quick open box (Ctrl+T): symbols across the project, from the running language
//! servers, or a line scan when none answers. Searches run off the UI thread, 150 ms after the last key.

use super::*;
use editor_pane::workspace_symbols::{WorkspaceSymbolResult, search_workspace_symbols};
use lsp_types::SymbolKind;
use std::time::Duration;

/// Wait after the last key before asking the servers.
const SEARCH_DELAY: Duration = Duration::from_millis(150);

impl FileFinder {
    pub(super) fn search_workspace_if_wanted(&mut self, cx: &mut Context<Self>) {
        let Mode::WorkspaceSymbols(text) = mode_of(&self.query) else { return };
        let query = text.trim().to_string();
        if query.is_empty() {
            self.workspace_results.clear();
            self.workspace_loading = false;
            self._workspace_task = None;
            return;
        }
        let Some(context) = self.workspace_context.clone() else { return };
        self.workspace_loading = true;
        self._workspace_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DELAY).await;
            let searched = query.clone();
            let results = cx.background_executor().spawn(async move { search_workspace_symbols(&context, &searched) }).await;
            let _ = this.update(cx, |finder, cx| {
                // A newer query started its own search; keep only the answer to the text shown.
                if !matches!(mode_of(&finder.query), Mode::WorkspaceSymbols(text) if text.trim() == query) {
                    return;
                }
                finder.workspace_results = results;
                finder.workspace_loading = false;
                finder.refresh_rows();
                cx.notify();
            });
        }));
    }

    pub(super) fn workspace_symbol_rows(&self, query: &str) -> Vec<Row> {
        if self.root.is_none() {
            return vec![Row::Message("Open a project folder first".to_string())];
        }
        if query.trim().is_empty() {
            return vec![Row::Message("Type a symbol name to search the project".to_string())];
        }
        let query = query.trim();
        (0..self.workspace_results.len())
            .map(|index| {
                let positions = fuzzy::fuzzy_match(&self.workspace_results[index].name, query).map(|found| found.positions).unwrap_or_default();
                Row::WorkspaceSymbol { index, positions }
            })
            .collect()
    }

    pub(super) fn workspace_symbol_target(&self, index: usize) -> Target {
        let Some(result) = self.workspace_results.get(index) else { return Target::Nothing };
        let line = result.range.as_ref().map(|range| range.start.line + 1);
        Target::FileAt { path: result.path.clone(), line }
    }

    pub(super) fn workspace_symbol_item(&self, index: usize, positions: &[usize]) -> CommandItem {
        let result = self.workspace_results[index].clone();
        let folder = relative_folder(self.root.as_deref(), &result);
        let positions = positions.to_vec();
        CommandItem::new().child(move |_, cx| workspace_symbol_row(&result, &folder, &positions, cx))
    }
}

/// "crates/hub/src/calls.rs:12", relative to the project when it is inside it.
fn relative_folder(root: Option<&Path>, result: &WorkspaceSymbolResult) -> String {
    let path = root.and_then(|root| result.path.strip_prefix(root).ok()).unwrap_or(&result.path);
    let mut text = path.to_string_lossy().replace('\\', "/");
    if let Some(range) = &result.range {
        text.push_str(&format!(":{}", range.start.line + 1));
    }
    text
}

fn workspace_symbol_row(result: &WorkspaceSymbolResult, place: &str, positions: &[usize], cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let container = result.container.as_deref().filter(|container| !container.is_empty()).map(|container| format!("{container} · ")).unwrap_or_default();
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(div().flex_none().w(px(64.)).truncate().text_xs().text_color(theme.muted_foreground).child(kind_label(result.kind)))
        .child(bold_matches(&result.name, positions))
        .child(div().flex_1().min_w_0().truncate().text_xs().opacity(0.7).child(format!("{container}{place}")))
}

fn kind_label(kind: SymbolKind) -> &'static str {
    match kind {
        SymbolKind::FUNCTION => "function",
        SymbolKind::METHOD => "method",
        SymbolKind::CONSTRUCTOR => "constructor",
        SymbolKind::CLASS => "class",
        SymbolKind::STRUCT => "struct",
        SymbolKind::ENUM => "enum",
        SymbolKind::ENUM_MEMBER => "variant",
        SymbolKind::INTERFACE => "interface",
        SymbolKind::MODULE | SymbolKind::NAMESPACE | SymbolKind::PACKAGE => "module",
        SymbolKind::CONSTANT => "constant",
        SymbolKind::FIELD | SymbolKind::PROPERTY => "field",
        SymbolKind::TYPE_PARAMETER => "type",
        SymbolKind::STRING => "heading",
        _ => "symbol",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn place_is_relative_with_line() {
        let result = WorkspaceSymbolResult {
            name: "Hub".into(),
            kind: SymbolKind::STRUCT,
            container: None,
            path: PathBuf::from("/p/crates/hub/src/hub.rs"),
            range: Some(lsp_types::Range::new(lsp_types::Position::new(11, 0), lsp_types::Position::new(11, 3))),
        };
        assert_eq!(relative_folder(Some(Path::new("/p")), &result), "crates/hub/src/hub.rs:12");
        assert_eq!(kind_label(SymbolKind::ENUM_MEMBER), "variant");
    }
}
