//! Caller and type hierarchies: who calls the function under the cursor, and which classes
//! the class under the cursor extends and is extended by. Both reuse the references panel.

use crate::references::{self, MAX_REFERENCES, ReferenceList, ReferenceRow};
use crate::symbol_actions::{SymbolRequest, line_reader};
use crate::{EditorPane, Overlay};
use gpui_kit::*;
use lsp_types::{CallHierarchyIncomingCall, Position, TypeHierarchyItem};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What a hierarchy request found: the panel title and its rows, or a line to show when there is nothing.
enum Found {
    List(String, Vec<ReferenceRow>),
    Nothing(String),
}

impl EditorPane {
    /// Lists every place that calls the function under the cursor, grouped by file.
    pub fn show_callers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_hierarchy(window, cx, callers);
    }

    /// Lists the classes the class under the cursor extends, then the classes that extend it.
    pub fn show_type_hierarchy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_hierarchy(window, cx, types);
    }

    fn run_hierarchy(&mut self, window: &mut Window, cx: &mut Context<Self>, find: fn(&SymbolRequest, &Path) -> Result<Found, String>) {
        let Some(request) = self.symbol_request(cx) else { return };
        let root = self.project_root.clone();
        self.symbol_task = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx.background_executor().spawn(async move { find(&request, &root) }).await;
            this.update_in(cx, |pane, _, cx| match found {
                Ok(Found::List(title, rows)) => {
                    pane.overlay = Some(Overlay::References(ReferenceList::titled(title, rows)));
                    cx.notify();
                }
                Ok(Found::Nothing(message)) => pane.say(message, cx),
                Err(message) => pane.say(format!("The language server couldn't answer: {message}"), cx),
            })
            .ok();
        }));
    }
}

fn callers(request: &SymbolRequest, root: &Path) -> Result<Found, String> {
    request.sync();
    let Some(item) = request.client.prepare_call_hierarchy(&request.path, request.position)?.into_iter().next() else {
        return Ok(Found::Nothing(format!("{} isn't a function the server can trace", request.word)));
    };
    let places = call_sites(request.client.incoming_calls(&item)?);
    if places.is_empty() {
        return Ok(Found::Nothing(format!("Nothing calls {}", item.name)));
    }
    let count = places.len();
    let mut texts = HashMap::new();
    let rows = references::group_references(places, root, line_reader(&request.client, &mut texts));
    Ok(Found::List(format!("Callers of {}: {count}", item.name), rows))
}

/// Each place a caller calls the function, at the call itself, not at the caller's name.
fn call_sites(calls: Vec<CallHierarchyIncomingCall>) -> Vec<(PathBuf, Position)> {
    let mut places = Vec::new();
    for call in calls {
        let Some(path) = lsp_client::uri_to_path(call.from.uri.as_str()) else { continue };
        if call.from_ranges.is_empty() {
            places.push((path, call.from.selection_range.start));
        } else {
            places.extend(call.from_ranges.iter().map(|range| (path.clone(), range.start)));
        }
    }
    places.truncate(MAX_REFERENCES);
    places
}

fn types(request: &SymbolRequest, root: &Path) -> Result<Found, String> {
    request.sync();
    let Some(item) = request.client.prepare_type_hierarchy(&request.path, request.position)?.into_iter().next() else {
        return Ok(Found::Nothing(format!("{} isn't a class or type the server can trace", request.word)));
    };
    let supertypes = request.client.supertypes(&item)?;
    let subtypes = request.client.subtypes(&item)?;
    if supertypes.is_empty() && subtypes.is_empty() {
        return Ok(Found::Nothing(format!("{} extends nothing and nothing extends it", item.name)));
    }
    let mut texts = HashMap::new();
    let mut rows = Vec::new();
    for (label, group) in [("Extends", supertypes), ("Extended by", subtypes)] {
        if group.is_empty() {
            continue;
        }
        rows.push(ReferenceRow::Section(format!("{label} ({})", group.len())));
        rows.extend(references::group_references(type_places(group), root, line_reader(&request.client, &mut texts)));
    }
    Ok(Found::List(format!("Type hierarchy of {}", item.name), rows))
}

fn type_places(items: Vec<TypeHierarchyItem>) -> Vec<(PathBuf, Position)> {
    items.into_iter().filter_map(|item| Some((lsp_client::uri_to_path(item.uri.as_str())?, item.selection_range.start))).take(MAX_REFERENCES).collect()
}

#[cfg(test)]
mod tests {
    use super::call_sites;
    use lsp_types::{CallHierarchyIncomingCall, CallHierarchyItem, Position, Range, SymbolKind, Uri};
    use std::str::FromStr;

    fn caller(uri: &str, line: u32, calls: &[u32]) -> CallHierarchyIncomingCall {
        let range = Range::new(Position::new(line, 0), Position::new(line, 4));
        CallHierarchyIncomingCall {
            from: CallHierarchyItem { name: "f".into(), kind: SymbolKind::FUNCTION, tags: None, detail: None, uri: Uri::from_str(uri).unwrap(), range, selection_range: range, data: None },
            from_ranges: calls.iter().map(|line| Range::new(Position::new(*line, 2), Position::new(*line, 5))).collect(),
        }
    }

    #[test]
    fn callers_point_at_each_call_or_at_the_caller() {
        let places = call_sites(vec![caller("file:///C:/p/a.php", 3, &[5, 9]), caller("file:///C:/p/b.php", 1, &[])]);
        let lines: Vec<(String, u32, u32)> = places.iter().map(|(path, at)| (path.file_name().unwrap().to_string_lossy().into_owned(), at.line, at.character)).collect();
        assert_eq!(lines, [("a.php".to_string(), 5, 2), ("a.php".to_string(), 9, 2), ("b.php".to_string(), 1, 0)]);
    }
}
