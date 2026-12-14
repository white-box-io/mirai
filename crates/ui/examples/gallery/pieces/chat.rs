//! Mirai's chat pieces from `ui`: messages, tool rows, plan, checks, notices, working line.

use crate::catalog::{Piece, Shared};
use agent::thread::ChatItem;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use std::sync::Arc;

const GROUP: &str = "Chat";

pub fn pieces() -> Vec<Piece> {
    vec![
        Piece::new("Messages", GROUP, "ui::chat_item: user, agent, thought, note, error.", messages).wide().search_words("chat message reply user agent"),
        Piece::new("Tool rows", GROUP, "ui::tool_row: running, done, failed.", tool_rows).wide().search_words("tool call edit read"),
        Piece::new("Plan", GROUP, "ui::plan: steps with status.", plan).search_words("steps todo"),
        Piece::new("Checks line", GROUP, "ui::checks_line: passed, failed, skipped.", checks).search_words("test build result"),
        Piece::new("Notice line", GROUP, "ui::notice_line with a repeat count.", notice).search_words("info notice"),
        Piece::new("Working line", GROUP, "ui::working_line: the timer while an agent works.", working).search_words("running timer loader"),
        Piece::new("Muted row", GROUP, "ui::muted_row: empty list text.", muted_row).search_words("empty"),
    ]
}

fn ignore_open_path() -> ui::OpenPath {
    Arc::new(|_, _, _| {})
}

fn messages(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let items = [
        ChatItem::User("Pull the orders table and check the paid flags.".into()),
        ChatItem::Thought("The user wants the live rows first, then a local compare.".into()),
        ChatItem::Agent("Pulled **orders** (1,204 rows). Three rows are paid without a gateway id.".into()),
        ChatItem::Note("Switched to Codex 02: Codex 01 hit its limit.".into()),
        ChatItem::Error("MySQL on port 3307 is not running.".into()),
    ];
    let open_path = ignore_open_path();
    let rows = items.iter().enumerate().map(|(index, item)| ui::chat_item(index, item, None, "gallery-chat", &open_path, Vec::new(), cx));
    v_flex().w_full().gap_3().children(rows).into_any_element()
}

fn tool_rows(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let open_path = ignore_open_path();
    v_flex()
        .w_full()
        .gap_1()
        .child(ui::tool_row("tool-read".into(), "Read crates/ui/src/ui.rs", "read", "completed", Some(&open_path), cx))
        .child(ui::tool_row("tool-edit".into(), "Edit crates/ui/src/kit/accounts.rs", "edit", "in_progress", Some(&open_path), cx))
        .child(ui::tool_row("tool-run".into(), "cargo check --workspace", "execute", "failed", None, cx))
        .into_any_element()
}

fn plan(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let steps = vec![
        ("Pull the tables".to_string(), "completed".to_string()),
        ("Compare paid flags".to_string(), "in_progress".to_string()),
        ("Write the report".to_string(), "pending".to_string()),
    ];
    div().w_full().child(ui::plan(&steps, cx)).into_any_element()
}

fn checks(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    let results = vec![("cargo check".to_string(), true), ("cargo test".to_string(), false)];
    let skipped = vec!["preview build".to_string()];
    div().w_full().child(ui::checks_line(&results, &skipped, cx)).into_any_element()
}

fn notice(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    div().w_full().child(ui::notice_line("Rate limit hit, retrying.", 3, cx)).into_any_element()
}

fn working(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    div().w_full().child(ui::working_line(74, cx)).into_any_element()
}

fn muted_row(_: &Shared, _: &mut Window, cx: &mut App) -> AnyElement {
    div().w_full().child(ui::muted_row("No recent projects", cx)).into_any_element()
}
