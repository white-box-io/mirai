//! Forwards the editor's completion, hover and go-to-definition requests to a language server.

use crate::EditorPane;
use crate::disk_snippets;
use crate::suggestions;
use crate::text_edits::offset_to_position;
use gpui_component::input::{
    CodeActionProvider, CompletionProvider, DefinitionProvider, DocumentColorProvider, DocumentRangeSemanticTokensProvider, EditorState, HoverProvider, Rope, RopeExt as _, ShowDocumentHandler,
};
use gpui_kit::*;
use lsp_client::{LspClient, normalize_path, uri_to_path};
use lsp_types::{CodeAction, CompletionContext, CompletionItem, CompletionResponse, Hover, LocationLink, Position};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// The file's path as the server knows it; a rename changes it.
pub type SharedPath = Rc<RefCell<PathBuf>>;

struct ServerProvider {
    client: Arc<LspClient>,
    path: SharedPath,
    pane: WeakEntity<EditorPane>,
    /// A .php template's HTML server and the path it keeps the template's HTML under.
    html: Option<HtmlCompanion>,
    /// For Ctrl+click on a path written in the code (path_links.rs).
    root: PathBuf,
}

/// Ctrl+click on written paths for a file with no language server.
struct PathLinkProvider {
    path: SharedPath,
    root: PathBuf,
}

impl DefinitionProvider for PathLinkProvider {
    fn definitions(&self, text: &Rope, offset: usize, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<Vec<LocationLink>>> {
        let (text, path, root) = (text.clone(), self.path.borrow().clone(), self.root.clone());
        cx.background_spawn(async move { Ok(crate::path_links::link_for(&text.to_string(), offset, &path, &root).into_iter().collect()) })
    }
}

/// The HTML language server's view of a PHP template: its PHP blocks blanked out, under a path of its own.
#[derive(Clone)]
pub struct HtmlCompanion {
    pub client: Arc<LspClient>,
    pub path: PathBuf,
}

impl HtmlCompanion {
    /// When `offset` is in the template's HTML, CSS or JS: syncs the HTML view and gives the client and path to ask.
    fn for_offset(&self, file: &std::path::Path, text: &str, offset: usize) -> Option<(Arc<LspClient>, PathBuf)> {
        let region = crate::embedded_regions::region_at(file, text, offset)?;
        if region == crate::embedded_regions::Region::Php || !self.client.is_alive() {
            return None;
        }
        self.client.sync_document(&self.path, &crate::embedded_regions::html_view(text));
        Some((self.client.clone(), self.path.clone()))
    }
}

/// Everything a background task needs; the editor's rope is cloned on the UI thread and
/// turned into a string inside the background task.
struct Query {
    client: Arc<LspClient>,
    path: PathBuf,
    text: Rope,
    position: Position,
}

impl Query {
    fn sync_text(&self, text: &str) {
        self.client.sync_document(&self.path, text);
    }
}

impl ServerProvider {
    fn query(&self, text: &Rope, offset: usize) -> Query {
        Query { client: self.client.clone(), path: self.path.borrow().clone(), text: text.clone(), position: text.offset_to_position(offset) }
    }
}

impl CompletionProvider for ServerProvider {
    fn completions(&self, text: &Rope, offset: usize, trigger: CompletionContext, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<CompletionResponse>> {
        let query = self.query(text, offset);
        let trigger_character = symbol_trigger(&trigger);
        let html = self.html.clone();
        cx.background_spawn(async move {
            let text = query.text.to_string();
            let response = match html.as_ref().and_then(|html| html.for_offset(&query.path, &text, offset)) {
                Some((client, path)) => client.completion(&path, query.position, trigger_character).map_err(anyhow::Error::msg)?,
                None => {
                    query.sync_text(&text);
                    query.client.completion(&query.path, query.position, trigger_character).map_err(anyhow::Error::msg)?
                }
            };
            let items = match response {
                Some(CompletionResponse::Array(items)) => items,
                Some(CompletionResponse::List(list)) => list.items,
                None => Vec::new(),
            };
            let ranked = suggestions::rank(items, &text, offset);
            let mut shown = if ranked.is_empty() && trigger_character.is_none() { suggestions::rank(suggestions::words_from_file(&text, offset), &text, offset) } else { ranked };
            if query.client.resolves_completions() {
                resolve_documentation(&query.client, &mut shown);
            }
            if let Some(emmet) = suggestions::emmet_item(&query.path, &text, offset) {
                // `!` alone is the HTML starter page (VS Code): it stands alone, so Enter takes it.
                if emmet.label == "!" {
                    shown.clear();
                }
                shown.insert(0, emmet);
            }
            shown.extend(disk_snippets::snippet_completion_items(&query.path, &text, offset));
            Ok(CompletionResponse::Array(shown))
        })
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        // `!` opens Emmet's HTML starter page, as in VS Code.
        new_text.chars().last().is_some_and(|last| last.is_alphanumeric() || "_.:>$@/<-!".contains(last))
    }
}

impl HoverProvider for ServerProvider {
    fn hover(&self, text: &Rope, offset: usize, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<Option<Hover>>> {
        let query = self.query(text, offset);
        let html = self.html.clone();
        cx.background_spawn(async move {
            let text = query.text.to_string();
            if let Some((client, path)) = html.as_ref().and_then(|html| html.for_offset(&query.path, &text, offset)) {
                return client.hover(&path, query.position).map_err(anyhow::Error::msg);
            }
            query.sync_text(&text);
            query.client.hover(&query.path, query.position).map_err(anyhow::Error::msg)
        })
    }
}

impl DefinitionProvider for ServerProvider {
    fn definitions(&self, text: &Rope, offset: usize, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<Vec<LocationLink>>> {
        let query = self.query(text, offset);
        let root = self.root.clone();
        cx.background_spawn(async move {
            let text = query.text.to_string();
            query.sync_text(&text);
            let links = query.client.definition(&query.path, query.position).map_err(anyhow::Error::msg)?;
            if links.is_empty() {
                return Ok(crate::path_links::link_for(&text, offset, &query.path, &root).into_iter().collect());
            }
            Ok(links)
        })
    }
}

impl CodeActionProvider for ServerProvider {
    fn id(&self) -> SharedString {
        "mirai-language-server".into()
    }

    fn code_actions(&self, state: Entity<EditorState>, range: std::ops::Range<usize>, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<Vec<CodeAction>>> {
        let text = state.read(cx).text().clone();
        let (client, path) = (self.client.clone(), self.path.borrow().clone());
        cx.background_spawn(async move {
            let text = text.to_string();
            let lsp_range = lsp_types::Range::new(offset_to_position(&text, range.start), offset_to_position(&text, range.end));
            client.sync_document(&path, &text);
            client.code_actions(&path, lsp_range).map_err(anyhow::Error::msg)
        })
    }

    fn perform_code_action(&self, _: Entity<EditorState>, action: CodeAction, _: bool, window: &mut Window, cx: &mut App) -> Task<anyhow::Result<()>> {
        let (client, pane) = (self.client.clone(), self.pane.clone());
        window.spawn(cx, async move |cx| {
            let ready = cx.background_executor().spawn(async move { with_edit(&client, action) }).await?;
            let Some(edit) = ready.edit else { return Ok(()) };
            pane.update_in(cx, |pane, window, cx| pane.apply_workspace_edit(edit, window, cx))?;
            Ok(())
        })
    }
}

impl DocumentColorProvider for ServerProvider {
    fn document_colors(&self, text: &Rope, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<Vec<lsp_types::ColorInformation>>> {
        let (client, path, text) = (self.client.clone(), self.path.borrow().clone(), text.clone());
        cx.background_spawn(async move {
            client.sync_document(&path, &text.to_string());
            client.document_colors(&path).map_err(anyhow::Error::msg)
        })
    }
}

/// The names Mirai's theme colours semantic tokens by; the server's own legend is mapped onto these.
const THEME_TOKEN_NAMES: [&str; 8] = ["namespace", "type", "variable.parameter", "variable", "property", "constant", "function", "function.method"];

/// The theme name for one of the server's token types. Keywords, strings, comments and numbers
/// are left to the syntax colours, so only names (types, functions, variables) change colour.
fn theme_token_index(server_type: &str) -> Option<u32> {
    let name = match server_type {
        "namespace" => "namespace",
        "type" | "class" | "enum" | "interface" | "struct" | "typeParameter" => "type",
        "parameter" => "variable.parameter",
        "variable" => "variable",
        "property" => "property",
        "enumMember" => "constant",
        "function" | "macro" => "function",
        "method" => "function.method",
        _ => return None,
    };
    THEME_TOKEN_NAMES.iter().position(|known| *known == name).map(|index| index as u32)
}

/// Rewrites token types from the server's legend to `THEME_TOKEN_NAMES`. Unmapped tokens keep
/// their place in the delta encoding but get an index the editor skips.
fn remap_semantic_tokens(tokens: &mut lsp_types::SemanticTokens, legend: &lsp_types::SemanticTokensLegend) {
    for token in &mut tokens.data {
        token.token_type = legend.token_types.get(token.token_type as usize).and_then(|kind| theme_token_index(kind.as_str())).unwrap_or(u32::MAX);
    }
}

impl DocumentRangeSemanticTokensProvider for ServerProvider {
    fn legend(&self) -> lsp_types::SemanticTokensLegend {
        lsp_types::SemanticTokensLegend { token_types: THEME_TOKEN_NAMES.iter().map(|name| lsp_types::SemanticTokenType::new(name)).collect(), token_modifiers: Vec::new() }
    }

    fn semantic_tokens(&self, text: &Rope, _: std::ops::Range<usize>, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<lsp_types::SemanticTokens>> {
        let whole = lsp_types::Range::new(Position::new(0, 0), text.offset_to_position(text.len()));
        let (client, path, text) = (self.client.clone(), self.path.borrow().clone(), text.clone());
        cx.background_spawn(async move {
            client.sync_document(&path, &text.to_string());
            let tokens = client.semantic_tokens(&path, whole).map_err(anyhow::Error::msg)?;
            let (Some(mut tokens), Some(legend)) = (tokens, client.semantic_legend()) else { return Ok(lsp_types::SemanticTokens::default()) };
            remap_semantic_tokens(&mut tokens, &legend);
            Ok(tokens)
        })
    }
}

/// Asks the server to fill in the edit when the action came without one.
fn with_edit(client: &LspClient, action: CodeAction) -> anyhow::Result<CodeAction> {
    if action.edit.is_some() || action.data.is_none() {
        return Ok(action);
    }
    client.resolve_code_action(&action).map_err(anyhow::Error::msg)
}

/// Servers send documentation only on resolve, so the first items without it are resolved.
const RESOLVE_LIMIT: usize = 10;
const RESOLVE_BUDGET: Duration = Duration::from_millis(150);

/// Positions of the first server items that have no documentation yet; words from the file have no `data` to resolve.
fn indices_to_resolve(items: &[CompletionItem]) -> Vec<usize> {
    items.iter().enumerate().filter(|(_, item)| item.documentation.is_none() && item.data.is_some()).map(|(index, _)| index).take(RESOLVE_LIMIT).collect()
}

/// Runs on the completion's background task; items that miss the budget keep no documentation.
fn resolve_documentation(client: &Arc<LspClient>, items: &mut [CompletionItem]) {
    let indices = indices_to_resolve(items);
    if indices.is_empty() {
        return;
    }
    let jobs: Vec<(usize, CompletionItem)> = indices.iter().map(|&index| (index, items[index].clone())).collect();
    let (sender, receiver) = mpsc::channel();
    let worker = client.clone();
    std::thread::spawn(move || {
        for (index, item) in jobs {
            let Ok(resolved) = worker.resolve_completion(&item) else { continue };
            if sender.send((index, resolved)).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + RESOLVE_BUDGET;
    while let Ok((index, resolved)) = receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        items[index].documentation = resolved.documentation;
    }
}

/// A single symbol like `.` that opened the menu; typed words are not trigger characters.
fn symbol_trigger(context: &CompletionContext) -> Option<char> {
    let mut characters = context.trigger_character.as_deref()?.chars();
    let first = characters.next()?;
    (characters.next().is_none() && !first.is_alphanumeric() && first != '_').then_some(first)
}

/// A file with no language server still gets Ctrl+click on the paths written in it.
pub fn install_path_links(editor: &Entity<EditorState>, path: SharedPath, root: PathBuf, pane: WeakEntity<EditorPane>, cx: &mut App) {
    let provider = Rc::new(PathLinkProvider { path: path.clone(), root });
    let show_document = show_document_handler(path, pane);
    editor.update(cx, |state, cx| {
        let lsp = state.lsp_mut();
        lsp.definition_provider = Some(provider);
        lsp.show_document = Some(show_document);
        state.refresh(cx);
    });
}

pub fn install_providers(editor: &Entity<EditorState>, client: Arc<LspClient>, path: SharedPath, html: Option<HtmlCompanion>, root: PathBuf, pane: WeakEntity<EditorPane>, cx: &mut App) {
    let provider = Rc::new(ServerProvider { client, path: path.clone(), pane: pane.clone(), html, root });
    let show_document = show_document_handler(path, pane);
    editor.update(cx, |state, cx| {
        let lsp = state.lsp_mut();
        lsp.completion_provider = Some(provider.clone());
        lsp.set_completion_highlighter(Rc::new(suggestions::highlight));
        lsp.snippet_expander = Some(Rc::new(suggest::snippet::expand));
        lsp.hover_provider = Some(provider.clone());
        lsp.definition_provider = Some(provider.clone());
        lsp.document_color_provider = Some(provider.clone());
        lsp.semantic_tokens_provider = Some(provider.clone());
        // The extension host's provider stays when a language server attaches after it.
        let server_id = provider.id();
        lsp.code_action_providers.retain(|kept| kept.id() != server_id);
        lsp.code_action_providers.insert(0, provider);
        lsp.show_document = Some(show_document);
        state.refresh(cx);
    });
}

/// Another file opens in a new tab; the same file falls through to the editor's own cursor move.
fn show_document_handler(own_path: SharedPath, pane: WeakEntity<EditorPane>) -> ShowDocumentHandler {
    Rc::new(move |params, window, cx| {
        let Some(target) = uri_to_path(params.uri.as_str()) else { return false };
        if normalize_path(&target) == normalize_path(&own_path.borrow()) {
            return false;
        }
        let position = params.selection.map(|range| range.start);
        if pane.upgrade().is_none() {
            return false;
        }
        let pane = pane.clone();
        window.defer(cx, move |window, cx| {
            pane.update(cx, |pane, cx| pane.open_at(target, position, window, cx)).ok();
        });
        true
    })
}

#[cfg(test)]
mod tests {
    use super::{indices_to_resolve, symbol_trigger};
    use lsp_types::{CompletionContext, CompletionItem, CompletionTriggerKind, Documentation};

    #[::core::prelude::v1::test]
    fn only_the_first_ten_items_without_documentation_are_resolved() {
        let mut items: Vec<CompletionItem> = (0..12).map(|index| CompletionItem { label: index.to_string(), data: Some(serde_json::Value::Null), ..Default::default() }).collect();
        items[0].documentation = Some(Documentation::String("done".into()));
        assert_eq!(indices_to_resolve(&items), (1..11).collect::<Vec<usize>>());
    }

    fn context(trigger_character: Option<&str>) -> CompletionContext {
        CompletionContext { trigger_kind: CompletionTriggerKind::TRIGGER_CHARACTER, trigger_character: trigger_character.map(str::to_string) }
    }

    #[test]
    fn semantic_token_types_map_onto_theme_names() {
        use lsp_types::{SemanticToken, SemanticTokenType, SemanticTokens, SemanticTokensLegend};
        let legend = SemanticTokensLegend { token_types: vec![SemanticTokenType::KEYWORD, SemanticTokenType::CLASS, SemanticTokenType::METHOD], token_modifiers: vec![] };
        let token = |token_type| SemanticToken { delta_line: 0, delta_start: 1, length: 1, token_type, token_modifiers_bitset: 0 };
        let mut tokens = SemanticTokens { result_id: None, data: vec![token(0), token(1), token(2), token(9)] };
        super::remap_semantic_tokens(&mut tokens, &legend);
        let names: Vec<Option<&str>> = tokens.data.iter().map(|token| super::THEME_TOKEN_NAMES.get(token.token_type as usize).copied()).collect();
        assert_eq!(names, vec![None, Some("type"), Some("function.method"), None]);
    }

    #[test]
    fn only_a_single_symbol_is_a_trigger_character() {
        assert_eq!(symbol_trigger(&context(Some("."))), Some('.'));
        assert_eq!(symbol_trigger(&context(Some("fo"))), None);
        assert_eq!(symbol_trigger(&context(Some("f"))), None);
        assert_eq!(symbol_trigger(&context(None)), None);
    }
}
