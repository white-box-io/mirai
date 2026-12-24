//! What the quick-open box shows after ">" (commands) and ":" (go to line): ranking and parsing, no drawing.

use std::sync::{LazyLock, Mutex};

use crate::fuzzy::fuzzy_match;
use crate::keymap::Command;

const MAX_RECENT_COMMANDS: usize = 20;

static RECENT_COMMANDS: LazyLock<Mutex<Vec<&'static str>>> = LazyLock::new(Default::default);

pub(crate) fn remember_command(label: &'static str) {
    // The palette calls this right before it makes the row's action.
    crate::keymap::extensions::picked(label);
    let Ok(mut recent) = RECENT_COMMANDS.lock() else { return };
    recent.retain(|known| *known != label);
    recent.insert(0, label);
    recent.truncate(MAX_RECENT_COMMANDS);
}

pub(crate) fn recent_commands() -> Vec<&'static str> {
    RECENT_COMMANDS.lock().map(|recent| recent.clone()).unwrap_or_default()
}

/// One palette row: the command's index and the matched letter positions in its label.
pub(crate) struct RankedCommand {
    pub index: usize,
    pub positions: Vec<usize>,
}

fn is_extension_command(command: &Command) -> bool {
    !command.id.is_empty() && !command.id.starts_with("mirai.")
}

/// With no query: Mirai's commands before extensions', and in each, recently used first, then list order.
/// With a query: best fuzzy match first, recently used winning ties.
pub(crate) fn rank_commands(commands: &[Command], recent: &[&str], query: &str) -> Vec<RankedCommand> {
    let recent_rank = |label: &str| recent.iter().position(|known| *known == label).unwrap_or(usize::MAX);
    if query.trim().is_empty() {
        let mut order: Vec<usize> = (0..commands.len()).collect();
        order.sort_by_key(|index| (is_extension_command(&commands[*index]), recent_rank(commands[*index].label)));
        return order.into_iter().map(|index| RankedCommand { index, positions: Vec::new() }).collect();
    }
    let mut matched: Vec<(i32, usize, usize, Vec<usize>)> = commands
        .iter()
        .enumerate()
        .filter_map(|(index, command)| fuzzy_match(command.label, query).map(|found| (found.score, recent_rank(command.label), index, found.positions)))
        .collect();
    matched.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    matched.into_iter().map(|(_, _, index, positions)| RankedCommand { index, positions }).collect()
}

/// "42" or "42:7" as (line, column), both 1-based.
pub(crate) fn parse_line_target(text: &str) -> Option<(u32, u32)> {
    let (line, column) = match text.trim().split_once(':') {
        Some((line, column)) => (line, column),
        None => (text.trim(), "1"),
    };
    let line: u32 = line.trim().parse().ok().filter(|line| *line > 0)?;
    let column: u32 = column.trim().parse().ok().filter(|column| *column > 0)?;
    Some((line, column))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::actions;

    actions!(command_palette_tests, [First, Second, Third]);

    fn sample() -> Vec<Command> {
        vec![
            Command { label: "Toggle sidebar", id: String::new(), key: None, from_user: false, editor_only: false, action: || Box::new(First) },
            Command { label: "Toggle theme", id: String::new(), key: None, from_user: false, editor_only: false, action: || Box::new(Second) },
            Command { label: "Save file", id: String::new(), key: Some("ctrl-s".into()), from_user: false, editor_only: false, action: || Box::new(Third) },
        ]
    }

    fn labels(commands: &[Command], ranked: &[RankedCommand]) -> Vec<&'static str> {
        ranked.iter().map(|row| commands[row.index].label).collect()
    }

    #[::core::prelude::v1::test]
    fn empty_query_puts_recent_first() {
        let commands = sample();
        let ranked = rank_commands(&commands, &["Save file", "Toggle theme"], "");
        assert_eq!(labels(&commands, &ranked), vec!["Save file", "Toggle theme", "Toggle sidebar"]);
    }

    #[::core::prelude::v1::test]
    fn query_filters_by_letters_in_order() {
        let commands = sample();
        let ranked = rank_commands(&commands, &[], "tgth");
        assert_eq!(labels(&commands, &ranked), vec!["Toggle theme"]);
    }

    #[::core::prelude::v1::test]
    fn recent_wins_a_tie() {
        let commands = sample();
        let ranked = rank_commands(&commands, &["Toggle theme"], "toggle");
        assert_eq!(labels(&commands, &ranked)[0], "Toggle theme");
    }

    #[::core::prelude::v1::test]
    fn extension_commands_follow_mirais_until_searched() {
        let mut commands = sample();
        commands.insert(0, Command { label: "Acme: Run lint", id: "acme.lint".into(), key: None, from_user: false, editor_only: false, action: || Box::new(First) });
        let ranked = rank_commands(&commands, &["Acme: Run lint"], "");
        assert_eq!(labels(&commands, &ranked).last(), Some(&"Acme: Run lint"));
        assert_eq!(labels(&commands, &rank_commands(&commands, &[], "lint")), vec!["Acme: Run lint"]);
    }

    #[::core::prelude::v1::test]
    fn line_target_takes_line_and_optional_column() {
        assert_eq!(parse_line_target("42"), Some((42, 1)));
        assert_eq!(parse_line_target(" 7:3 "), Some((7, 3)));
        assert_eq!(parse_line_target("0"), None);
        assert_eq!(parse_line_target("abc"), None);
        assert_eq!(parse_line_target(""), None);
    }
}
