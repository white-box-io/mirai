//! Completion, hover and go-to-definition from VS Code extensions (Intelephense, ESLint's fixes, ...). When an
//! extension provides one of these for a file's language, the editor's provider is wrapped: the extension is asked
//! first and the language server's answer (if the file has one) is added after it.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::RecvTimeoutError;

use gpui_component::input::{CompletionProvider, DefinitionProvider, EditorState, HoverProvider, Rope, RopeExt as _};
use gpui_kit::*;
use lsp_types::{CompletionContext, CompletionResponse, Hover, HoverContents, InlineCompletionContext, InlineCompletionItem, InlineCompletionResponse, LocationLink};
use serde_json::Value;
use vscode_exthost::app_host::app_host;
use vscode_exthost::features::language::FeatureReply;
use vscode_exthost::features::registry::ProviderKind;

use crate::EditorPane;
use crate::host_edits::{doc_uri, host_language_id};
use crate::host_language_convert::{completion_items, definition_links, hover};
use crate::suggestions;

const WAIT: std::time::Duration = std::time::Duration::from_secs(4);

struct HostProvider {
    path: PathBuf,
    completion: Option<Rc<dyn CompletionProvider>>,
    hover: Option<Rc<dyn HoverProvider>>,
    definition: Option<Rc<dyn DefinitionProvider>>,
    /// Inline completion lists the host keeps for this file (see host_inline).
    inline: crate::host_inline::LiveLists,
}

/// Asks every extension provider of `kind` for the file; each answer that came back in time.
fn ask_host(path: &PathBuf, kind: ProviderKind, ask: impl Fn(&vscode_exthost::features::language::LanguageFeatures, u64, &vscode_exthost::docs::uri::DocUri) -> FeatureReply) -> Vec<Value> {
    ask_host_within(path, kind, WAIT, ask)
}

/// `ask_host` with its own wait, for requests that search the whole project.
pub(crate) fn ask_host_within(
    path: &PathBuf,
    kind: ProviderKind,
    wait: std::time::Duration,
    ask: impl Fn(&vscode_exthost::features::language::LanguageFeatures, u64, &vscode_exthost::docs::uri::DocUri) -> FeatureReply,
) -> Vec<Value> {
    let Some(linked) = app_host().linked().filter(|linked| linked.is_running()) else { return Vec::new() };
    let uri = doc_uri(path);
    let handles: Vec<u64> = linked.registry.lock().map(|registry| registry.providers_for(kind, &host_language_id(path), "file", &uri.path).into_iter().map(|provider| provider.handle).collect()).unwrap_or_default();
    let receivers: Vec<FeatureReply> = handles.into_iter().map(|handle| ask(&linked.language, handle, &uri)).collect();
    receivers
        .into_iter()
        .filter_map(|receiver| match receiver.recv_timeout(wait) {
            Ok(Ok(value)) if !value.is_null() => Some(value),
            Ok(_) | Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => None,
        })
        .collect()
}

impl CompletionProvider for HostProvider {
    fn completions(&self, text: &Rope, offset: usize, trigger: CompletionContext, window: &mut Window, cx: &mut App) -> Task<anyhow::Result<CompletionResponse>> {
        let inner = self.completion.as_ref().map(|inner| inner.completions(text, offset, trigger.clone(), window, cx));
        let position = text.offset_to_position(offset);
        let trigger_character = trigger.trigger_character.as_deref().and_then(|typed| typed.chars().next()).filter(|first| !first.is_alphanumeric() && *first != '_');
        let (path, text) = (self.path.clone(), text.clone());
        cx.background_spawn(async move {
            let answers = ask_host(&path, ProviderKind::Completion, |features, handle, uri| features.completions(handle, uri, position.line, position.character, trigger_character));
            let host_items: Vec<_> = answers.iter().flat_map(completion_items).collect();
            let mut shown = if host_items.is_empty() { Vec::new() } else { suggestions::rank(host_items, &text.to_string(), offset) };
            if let Some(inner) = inner {
                let more = match inner.await {
                    Ok(CompletionResponse::Array(items)) => items,
                    Ok(CompletionResponse::List(list)) => list.items,
                    Err(_) => Vec::new(),
                };
                for item in more {
                    if !shown.iter().any(|existing| existing.label == item.label) {
                        shown.push(item);
                    }
                }
            }
            Ok(CompletionResponse::Array(shown))
        })
    }

    /// Extensions' ghost text first (AI extensions), else the language server's.
    fn inline_completion(&self, text: &Rope, offset: usize, trigger: InlineCompletionContext, window: &mut Window, cx: &mut App) -> Task<anyhow::Result<InlineCompletionResponse>> {
        let inner = self.completion.as_ref().map(|inner| inner.inline_completion(text, offset, trigger, window, cx));
        let (path, text, lists) = (self.path.clone(), text.clone(), self.inline.clone());
        cx.background_spawn(async move {
            if let Some(item) = crate::host_inline::host_inline_completion(&path, &text, offset, &lists) {
                return Ok(InlineCompletionResponse::Array(vec![item]));
            }
            match inner {
                Some(inner) => inner.await,
                None => Ok(InlineCompletionResponse::Array(Vec::new())),
            }
        })
    }

    fn inline_completion_accepted(&self, item: &InlineCompletionItem, window: &mut Window, cx: &mut App) {
        if !crate::host_inline::accepted(item, &self.inline)
            && let Some(inner) = &self.completion
        {
            inner.inline_completion_accepted(item, window, cx);
        }
    }

    fn is_completion_trigger(&self, offset: usize, new_text: &str, cx: &mut App) -> bool {
        if self.completion.as_ref().is_some_and(|inner| inner.is_completion_trigger(offset, new_text, cx)) {
            return true;
        }
        let Some(last) = new_text.chars().last() else { return false };
        if last.is_alphanumeric() || last == '_' {
            return true;
        }
        let Some(linked) = app_host().linked() else { return false };
        let uri = doc_uri(&self.path);
        let registry = linked.registry.lock();
        registry.is_ok_and(|registry| registry.providers_for(ProviderKind::Completion, &host_language_id(&self.path), "file", &uri.path).iter().any(|provider| provider.trigger_characters.iter().any(|character| character.ends_with(last))))
    }
}

impl HoverProvider for HostProvider {
    fn hover(&self, text: &Rope, offset: usize, window: &mut Window, cx: &mut App) -> Task<anyhow::Result<Option<Hover>>> {
        let inner = self.hover.as_ref().map(|inner| inner.hover(text, offset, window, cx));
        let position = text.offset_to_position(offset);
        let path = self.path.clone();
        cx.background_spawn(async move {
            let answers = ask_host(&path, ProviderKind::Hover, |features, handle, uri| features.hover(handle, uri, position.line, position.character));
            let mut found: Vec<Hover> = answers.iter().filter_map(hover).collect();
            if let Some(inner) = inner
                && let Ok(Some(server)) = inner.await
            {
                found.push(server);
            }
            Ok(merge_hovers(found))
        })
    }
}

/// Several hovers as one: their markdown one under another.
fn merge_hovers(mut hovers: Vec<Hover>) -> Option<Hover> {
    if hovers.len() <= 1 {
        return hovers.pop();
    }
    let range = hovers.iter().find_map(|hover| hover.range);
    let text = |contents: &HoverContents| match contents {
        HoverContents::Markup(markup) => markup.value.clone(),
        HoverContents::Scalar(lsp_types::MarkedString::String(text)) => text.clone(),
        HoverContents::Scalar(lsp_types::MarkedString::LanguageString(code)) => format!("```{}\n{}\n```", code.language, code.value),
        HoverContents::Array(parts) => parts
            .iter()
            .map(|part| match part {
                lsp_types::MarkedString::String(text) => text.clone(),
                lsp_types::MarkedString::LanguageString(code) => format!("```{}\n{}\n```", code.language, code.value),
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    };
    let value = hovers.iter().map(|hover| text(&hover.contents)).collect::<Vec<_>>().join("\n\n---\n\n");
    Some(Hover { contents: HoverContents::Markup(lsp_types::MarkupContent { kind: lsp_types::MarkupKind::Markdown, value }), range })
}

impl DefinitionProvider for HostProvider {
    fn definitions(&self, text: &Rope, offset: usize, window: &mut Window, cx: &mut App) -> Task<anyhow::Result<Vec<LocationLink>>> {
        let inner = self.definition.as_ref().map(|inner| inner.definitions(text, offset, window, cx));
        let position = text.offset_to_position(offset);
        let path = self.path.clone();
        // Document links count columns in UTF-16 units.
        let link_position = crate::text_edits::offset_to_position_rope(text, offset);
        cx.background_spawn(async move {
            let answers = ask_host(&path, ProviderKind::Definition, |features, handle, uri| features.definition(handle, uri, position.line, position.character));
            let mut links: Vec<LocationLink> = answers.iter().flat_map(definition_links).collect();
            if links.is_empty()
                && let Some(inner) = inner
            {
                links = inner.await.unwrap_or_default();
            }
            // Last: an extension's document link under the caret (a file named in config, an import).
            if links.is_empty() {
                links.extend(crate::host_hints::host_file_link_at(&path, link_position));
            }
            Ok(links)
        })
    }
}

impl EditorPane {
    /// Files whose language an extension serves get the extension's completion, hover and definition. Runs with
    /// the diagnostics poll, so it also catches extensions that register after the file opened.
    pub(crate) fn install_host_language_providers(&mut self, cx: &mut Context<Self>) {
        thread_local! {
            /// Host, registry version and open host documents at the last look: nothing to do until one changes.
            static LAST: std::cell::Cell<(u64, u64, usize)> = const { std::cell::Cell::new((0, 0, 0)) };
        }
        let Some(linked) = app_host().linked() else { return };
        let Ok(registry) = linked.registry.lock() else { return };
        let seen = (linked.generation, registry.version(), self.files.iter().filter(|file| file.host_doc.is_some()).count());
        if LAST.with(|last| last.replace(seen)) == seen {
            return;
        }
        let wanted: Vec<(Entity<EditorState>, PathBuf)> = self
            .files
            .iter_mut()
            .filter(|file| file.host_doc.is_some() && !file.host_features)
            .filter_map(|file| {
                let uri = doc_uri(&file.path);
                if !registry.has_providers_for(&host_language_id(&file.path), "file", &uri.path) {
                    return None;
                }
                file.host_features = true;
                Some((file.editor.clone(), file.path.clone()))
            })
            .collect();
        drop(registry);
        let pane = cx.weak_entity();
        for (editor, path) in wanted {
            let pane = pane.clone();
            editor.update(cx, |state, cx| {
                let lsp = state.lsp_mut();
                // Installed once: the provider finds the running host on each request, so a restarted host needs no
                // new one. The language server's providers stay under it.
                lsp.code_action_providers.push(Rc::new(crate::host_actions::HostCodeActions { path: path.clone(), pane }));
                let provider = Rc::new(HostProvider { path, completion: lsp.completion_provider.take(), hover: lsp.hover_provider.take(), definition: lsp.definition_provider.take(), inline: Default::default() });
                lsp.completion_provider = Some(provider.clone());
                lsp.hover_provider = Some(provider.clone());
                lsp.definition_provider = Some(provider);
                state.refresh(cx);
            });
        }
    }
}
