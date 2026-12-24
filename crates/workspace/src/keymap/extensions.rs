//! What extensions add to the window's commands: their command palette rows and their keybindings. Mirai's own
//! bindings and the user's keybindings.json always win over an extension's.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};

use ext_host_ui::{ContributedCommand, ContributedKeybinding, ExtHost, ExtHostEvent};
use gpui_kit::*;
use keymap_core::{DefaultBinding, Source, UserBinding};
use serde_json::Value;

use super::{Command, EDITOR_CONTEXT, KEY_CONTEXT, MIRAI_START, keybindings_path, keystrokes_of, reload_keys};

/// Context keys that mean "an editor has focus"; GPUI's editor context checks that for them.
const EDITOR_KEYS: [&str; 3] = ["editorTextFocus", "editorFocus", "textInputFocus"];

/// Runs an extension's command, from a palette row or a key.
#[derive(Clone, PartialEq, gpui_kit::Action)]
#[action(namespace = mirai, no_json)]
pub(crate) struct RunExtensionCommand {
    command: String,
    args: Option<Value>,
}

#[derive(Clone, PartialEq)]
struct PaletteCommand {
    label: &'static str,
    id: String,
}

/// An extension keybinding that applies now, with its key in GPUI's form.
#[derive(Debug, Clone, PartialEq)]
struct ExtensionKey {
    command: String,
    key: String,
    when: String,
    args: Option<Value>,
}

#[derive(Default)]
struct Contributed {
    palette: Vec<PaletteCommand>,
    keys: Vec<ExtensionKey>,
    /// Every contributed command id, listed or not: keybindings.json may name any of them.
    ids: Vec<String>,
    /// The keys bound now: command, key, and whether it is the user's.
    bound: Vec<(String, String, bool)>,
}

static CONTRIBUTED: Mutex<Option<Contributed>> = Mutex::new(None);

/// The palette row picked last; its action is made right after.
static PICKED: Mutex<&'static str> = Mutex::new("");

fn contributed() -> MutexGuard<'static, Option<Contributed>> {
    CONTRIBUTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn picked(label: &'static str) {
    *PICKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = label;
}

pub(super) fn knows(command: &str) -> bool {
    contributed().as_ref().is_some_and(|known| known.ids.iter().any(|id| id == command))
}

/// Follows the shared host: palette rows and keys change when its extensions or context keys do.
pub(super) fn watch(cx: &mut App) {
    cx.on_action(run_extension_command);
    let host = ExtHost::global(cx);
    cx.subscribe(&host, |host, event: &ExtHostEvent, cx| {
        if matches!(event, ExtHostEvent::Changed) {
            sync(&host, cx);
        }
    })
    .detach();
}

fn run_extension_command(action: &RunExtensionCommand, cx: &mut App) {
    let args = action.args.clone().into_iter().collect();
    ExtHost::global(cx).update(cx, |host, cx| host.run_command(&action.command, args, cx));
}

fn sync(host: &Entity<ExtHost>, cx: &mut App) {
    let (palette, keys, ids) = {
        let host = host.read(cx);
        let palette = palette_of(&host.palette_commands());
        let keys = translate(&host.contributions.keybindings, &host.when_keys());
        let ids: Vec<String> = host.contributions.commands.iter().map(|command| command.id.clone()).chain(keys.iter().map(|key| key.command.clone())).collect();
        (palette, keys, ids)
    };
    let rebind = {
        let mut known = contributed();
        let known = known.get_or_insert_with(Contributed::default);
        let rebind = known.keys != keys || known.ids != ids;
        (known.palette, known.keys, known.ids) = (palette, keys, ids);
        rebind
    };
    if rebind {
        reload_keys(cx);
    }
}

/// Labels live as long as the app, as the palette's rows expect; each distinct one is kept once.
fn keep(label: String) -> &'static str {
    static LABELS: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut labels = LABELS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let labels = labels.get_or_insert_with(HashSet::new);
    if let Some(kept) = labels.get(label.as_str()) {
        return kept;
    }
    let kept: &'static str = Box::leak(label.into_boxed_str());
    labels.insert(kept);
    kept
}

/// A row for each command with a title; two with the same text get their id added, so each row runs its own.
fn palette_of(commands: &[ContributedCommand]) -> Vec<PaletteCommand> {
    let mut seen = HashSet::new();
    commands
        .iter()
        .filter(|command| !command.title.is_empty())
        .map(|command| {
            let mut label = command.label();
            if !seen.insert(label.clone()) {
                label = format!("{label} ({})", command.id);
            }
            PaletteCommand { label: keep(label), id: command.id.clone() }
        })
        .collect()
}

/// The action of the row picked last.
fn picked_action() -> Box<dyn Action> {
    let label = *PICKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let command = contributed().as_ref().and_then(|known| known.palette.iter().find(|row| row.label == label).map(|row| row.id.clone())).unwrap_or_default();
    Box::new(RunExtensionCommand { command, args: None })
}

pub(super) fn palette_rows() -> Vec<Command> {
    let known = contributed();
    let Some(known) = known.as_ref() else { return Vec::new() };
    known
        .palette
        .iter()
        .map(|row| {
            let bound = known.bound.iter().rev().find(|(command, _, user)| *user && *command == row.id).or_else(|| known.bound.iter().find(|(command, _, _)| *command == row.id));
            Command {
                label: row.label,
                id: row.id.clone(),
                key: bound.map(|(_, key, _)| SharedString::from(key.clone())),
                from_user: bound.is_some_and(|(_, _, user)| *user),
                editor_only: false,
                action: picked_action,
            }
        })
        .collect()
}

/// The extension keybindings whose `when` holds, with keys GPUI can express.
fn translate(bindings: &[ContributedKeybinding], context: &std::collections::HashMap<String, Value>) -> Vec<ExtensionKey> {
    let mut context = context.clone();
    context.extend(EDITOR_KEYS.map(|key| (key.to_string(), Value::Bool(true))));
    bindings
        .iter()
        .filter(|binding| ext_host_ui::when::holds(&binding.when, &context))
        .filter_map(|binding| {
            let key = keymap_core::keys::vscode_to_gpui(&binding.key)?;
            Some(ExtensionKey { command: binding.command.clone(), key, when: binding.when.clone(), args: binding.args.clone() })
        })
        .collect()
}

/// An extension key that needs editor focus is bound in the editor only.
fn context_of(when: Option<&str>) -> &'static str {
    let needs_editor = when.is_some_and(|when| when.split(['&', '|', ' ', '(', ')']).any(|term| EDITOR_KEYS.contains(&term)));
    if needs_editor { EDITOR_CONTEXT } else { KEY_CONTEXT }
}

type Chords = Vec<(Modifiers, String)>;

fn chords(keystrokes: impl IntoIterator<Item = Keystroke>) -> Chords {
    keystrokes.into_iter().map(|keystroke| (keystroke.modifiers, keystroke.key)).collect()
}

/// Whether one key is the other or its first part, so that both could not work.
fn overlaps(one: &Chords, other: &Chords) -> bool {
    one.iter().zip(other).all(|(left, right)| left == right)
}

fn user_entries() -> Vec<UserBinding> {
    let text = std::fs::read_to_string(keybindings_path()).unwrap_or_default();
    let (entries, _) = keymap_core::read_user_file(&text);
    entries.into_iter().filter(|entry| knows(&keymap_core::resolve::command_id(&entry.command))).collect()
}

/// Binds the extension keys again. Defaults go first and give way to any other binding on the same keys; the
/// user's keys for extension commands go last, so they win.
pub(super) fn install_keys(cx: &mut App) {
    let name = RunExtensionCommand { command: String::new(), args: None }.name();
    let all: Vec<KeyBinding> = cx.key_bindings().borrow().bindings().cloned().collect();
    let start = MIRAI_START.load(Ordering::SeqCst).min(all.len());
    let removed_before_start = all[..start].iter().filter(|binding| binding.action().name() == name).count();
    let others: Vec<KeyBinding> = all.into_iter().filter(|binding| binding.action().name() != name).collect();
    let taken: Vec<Chords> = others.iter().map(|binding| chords(binding.keystrokes().iter().map(|keystroke| keystroke.inner().clone()))).collect();

    let keys = contributed().as_ref().map(|known| known.keys.clone()).unwrap_or_default();
    let defaults: Vec<DefaultBinding> = keys
        .iter()
        .map(|key| DefaultBinding { command: key.command.clone(), key: Some(key.key.clone()), when: (!key.when.is_empty()).then(|| key.when.clone()) })
        .collect();
    let resolved = keymap_core::resolve(&defaults, &user_entries());

    let (mut first, mut last, mut bound) = (Vec::new(), Vec::new(), Vec::new());
    for binding in resolved.bindings {
        let user = binding.source == Source::User;
        if !user && taken.iter().any(|other| overlaps(&chords(keystrokes_of(&binding.key)), other)) {
            continue;
        }
        let args = if user {
            binding.args.clone()
        } else {
            keys.iter().find(|key| key.command == binding.command && key.key == binding.key).and_then(|key| key.args.clone())
        };
        let action = Box::new(RunExtensionCommand { command: binding.command.clone(), args });
        let Ok(predicate) = KeyBindingContextPredicate::parse(context_of(binding.when_text.as_deref())) else { continue };
        let Ok(key_binding) = KeyBinding::load(&binding.key, action, Some(Rc::new(predicate)), false, None, cx) else { continue };
        bound.push((binding.command, binding.key, user));
        if user { last.push(key_binding) } else { first.push(key_binding) }
    }

    if let Some(known) = contributed().as_mut() {
        known.bound = bound;
    }
    MIRAI_START.store(start - removed_before_start + first.len(), Ordering::SeqCst);
    cx.clear_key_bindings();
    cx.bind_keys(first.into_iter().chain(others).chain(last).collect::<Vec<_>>());
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn binding(key: &str, when: &str) -> ContributedKeybinding {
        ContributedKeybinding { command: "acme.run".into(), key: key.into(), when: when.into(), args: None }
    }

    fn keys_of(bindings: &[ContributedKeybinding]) -> Vec<String> {
        translate(bindings, &HashMap::new()).into_iter().map(|key| key.key).collect()
    }

    #[::core::prelude::v1::test]
    fn keys_and_chords_take_gpui_form() {
        let bindings = [binding("Ctrl+K Ctrl+X", ""), binding("shift+alt+f", "editorTextFocus")];
        assert_eq!(keys_of(&bindings), ["ctrl-k ctrl-x", "alt-shift-f"]);
    }

    #[::core::prelude::v1::test]
    fn unusable_keys_and_false_clauses_are_left_out() {
        let bindings = [binding("ctrl+[KeyA]", ""), binding("ctrl+e", "acme.on"), binding("ctrl+e", "!editorTextFocus")];
        assert!(keys_of(&bindings).is_empty());
    }

    #[::core::prelude::v1::test]
    fn editor_clauses_bind_in_the_editor() {
        assert_eq!(context_of(Some("editorTextFocus && acme.on")), EDITOR_CONTEXT);
        assert_eq!(context_of(Some("acme.on")), KEY_CONTEXT);
        assert_eq!(context_of(None), KEY_CONTEXT);
    }

    #[::core::prelude::v1::test]
    fn a_key_overlaps_itself_and_its_first_chord() {
        let of = |text: &str| chords(keystrokes_of(text));
        assert!(overlaps(&of("ctrl-k"), &of("ctrl-k ctrl-x")));
        assert!(overlaps(&of("ctrl-s"), &of("ctrl-s")));
        assert!(!overlaps(&of("ctrl-k ctrl-x"), &of("ctrl-k ctrl-s")));
    }
}
