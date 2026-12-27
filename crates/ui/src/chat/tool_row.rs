//! A tool call on one 28 px line: icon by kind, verb, object, and a mark while it runs or when it failed.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;

use crate::{OpenPath, synara};

struct KindLook {
    icon: &'static str,
    done: &'static str,
    doing: &'static str,
    /// Words a title may start with that only repeat the verb.
    repeats: &'static [&'static str],
}

fn look(icon: &'static str, done: &'static str, doing: &'static str, repeats: &'static [&'static str]) -> Option<KindLook> {
    Some(KindLook { icon, done, doing, repeats })
}

fn kind_look(kind: &str) -> Option<KindLook> {
    match kind {
        "read" => look("file-code", "Read", "Reading", &["read"]),
        "edit" => look("pencil", "Edited", "Editing", &["edit", "edited", "write"]),
        "delete" => look("trash", "Deleted", "Deleting", &["delete"]),
        "move" => look("arrow-right", "Moved", "Moving", &["move"]),
        "search" => look("search", "Searched", "Searching", &["search", "searched"]),
        "execute" => look("terminal", "Ran", "Running", &["run", "ran"]),
        "fetch" => look("globe", "Web", "Browsing", &["fetch", "web"]),
        "think" => look("brain", "Thought", "Thinking", &["think"]),
        _ => None,
    }
}

fn without_repeated_verb<'a>(title: &'a str, repeats: &[&str]) -> &'a str {
    match title.split_once(' ') {
        Some((first, rest)) if repeats.iter().any(|word| first.eq_ignore_ascii_case(word)) => rest.trim_start(),
        _ => title,
    }
}

/// The verb and the object of a call; an unknown kind takes the title's first words as its verb.
fn parts<'a>(title: &'a str, look: Option<&KindLook>, verb: &'static str) -> (String, &'a str) {
    let title = title.lines().next().unwrap_or_default().trim();
    match look {
        Some(look) => (verb.to_string(), without_repeated_verb(title, look.repeats)),
        None => match title.split_once(' ') {
            Some((first, rest)) => (first.to_string(), rest),
            None => (String::new(), title),
        },
    }
}

/// What a running call is doing: ("Reading", "vcard/router.php").
pub fn live_tool_parts(title: &str, kind: &str) -> (String, String) {
    let look = kind_look(kind);
    let (verb, object) = parts(title, look.as_ref(), look.as_ref().map(|look| look.doing).unwrap_or_default());
    (verb, object.to_string())
}

/// The path a file call's object ends with, to open it on a click.
fn file_target<'a>(object: &'a str, kind: &str) -> Option<&'a str> {
    if !matches!(kind, "read" | "edit" | "delete" | "move") {
        return None;
    }
    object.split_whitespace().last().filter(|word| word.contains('/') || word.contains('\\') || word.contains('.'))
}

pub fn tool_row(id: SharedString, title: &str, kind: &str, status: &str, open_path: Option<&OpenPath>, cx: &App) -> impl IntoElement {
    let palette = theme::palette(cx);
    let look = kind_look(kind);
    let (verb, object) = parts(title, look.as_ref(), look.as_ref().map(|look| look.done).unwrap_or_default());
    let icon = look.map(|look| look.icon).unwrap_or("plug");
    let object_text = div().min_w_0().truncate().font_family(cx.theme().mono_font_family.clone()).text_size(synara::ui_sm_size(cx)).text_color(palette.text_muted).child(object.to_string());
    let object_part = match (open_path, file_target(object, kind)) {
        (Some(open_path), Some(path)) => {
            let (open_path, path) = (open_path.clone(), path.to_string());
            object_text
                .id(id)
                .cursor_pointer()
                .hover(|style| style.underline())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    open_path(&path, window, cx)
                })
                .into_any_element()
        }
        _ => object_text.into_any_element(),
    };
    let mark = match status {
        "completed" => None,
        "failed" => Some(crate::mirai_icon("x-circle").text_color(palette.red).into_any_element()),
        _ => Some(crate::spinner(palette.text_muted).into_any_element()),
    };
    h_flex()
        .w_full()
        .min_w_0()
        .h(px(28.))
        .gap(px(8.))
        .items_center()
        .text_size(synara::ui_size(cx))
        .child(crate::mirai_icon(icon).text_color(palette.text_muted))
        .children((!verb.is_empty()).then(|| div().flex_none().text_color(palette.text_soft).child(verb)))
        .child(object_part)
        .children(mark.map(|mark| div().flex_none().ml_auto().pl(px(8.)).child(mark)))
}

#[cfg(test)]
mod tests {
    use super::{file_target, live_tool_parts};

    #[::core::prelude::v1::test]
    fn the_verb_is_not_said_twice() {
        assert_eq!(live_tool_parts("Read vcard/router.php", "read"), ("Reading".to_string(), "vcard/router.php".to_string()));
        assert_eq!(live_tool_parts("cargo check", "execute"), ("Running".to_string(), "cargo check".to_string()));
        assert_eq!(live_tool_parts("mcp query", "other"), ("mcp".to_string(), "query".to_string()));
    }

    #[::core::prelude::v1::test]
    fn only_file_calls_open_a_path() {
        assert_eq!(file_target("vcard/router.php", "read"), Some("vcard/router.php"));
        assert_eq!(file_target("vcard/router.php", "search"), None);
        assert_eq!(file_target("the notes", "read"), None);
    }
}
