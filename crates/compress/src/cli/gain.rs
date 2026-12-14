//! `mirai-compress gain`: how many tokens shortening saved, in total, per day and per command.

use std::collections::BTreeMap;

use super::gain_log::{self, LogEntry};

const BYTES_PER_TOKEN: u64 = 4;
const DAYS_SHOWN: usize = 7;
const COMMANDS_SHOWN: usize = 10;
const SECONDS_PER_DAY: u64 = 86_400;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Totals {
    pub runs: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

impl Totals {
    fn add(&mut self, entry: &LogEntry) {
        self.runs += 1;
        self.bytes_in += entry.bytes_in;
        self.bytes_out += entry.bytes_out;
    }

    pub fn tokens_saved(&self) -> u64 {
        self.bytes_in.saturating_sub(self.bytes_out) / BYTES_PER_TOKEN
    }

    fn percent_saved(&self) -> u64 {
        if self.bytes_in == 0 { 0 } else { self.bytes_in.saturating_sub(self.bytes_out) * 100 / self.bytes_in }
    }
}

/// All logged runs added up. Re-reads the log only when its size changed, so a UI can call it every frame.
pub fn logged_totals() -> Totals {
    static CACHE: std::sync::Mutex<Option<(u64, Totals)>> = std::sync::Mutex::new(None);
    let size = gain_log::log_path().and_then(|path| std::fs::metadata(path).ok()).map(|meta| meta.len()).unwrap_or(0);
    let mut cache = CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match *cache {
        Some((cached_size, cached_totals)) if cached_size == size => cached_totals,
        _ => {
            let fresh = totals(gain_log::read_all().iter());
            *cache = Some((size, fresh));
            fresh
        }
    }
}

pub fn gain() -> i32 {
    print!("{}", report(&gain_log::read_all()));
    0
}

pub fn report(entries: &[LogEntry]) -> String {
    if entries.is_empty() {
        return "No runs logged yet.\n".to_string();
    }
    let mut text = String::new();
    let total = totals(entries.iter());
    text.push_str(&format!(
        "Tokens saved: {}  ({} runs, {}% of output removed)\n\nLast {DAYS_SHOWN} days\n",
        group_digits(total.tokens_saved()),
        total.runs,
        total.percent_saved()
    ));
    for (day, day_totals) in by_key(entries, |entry| day_label(entry.time)).into_iter().rev().take(DAYS_SHOWN) {
        text.push_str(&row(&day, &day_totals));
    }
    text.push_str("\nTop commands\n");
    let mut commands: Vec<_> = by_key(entries, |entry| entry.command.clone()).into_iter().collect();
    commands.sort_by_key(|(_, command_totals)| std::cmp::Reverse(command_totals.tokens_saved()));
    for (command, command_totals) in commands.into_iter().take(COMMANDS_SHOWN) {
        text.push_str(&row(&command, &command_totals));
    }
    text
}

fn row(label: &str, row_totals: &Totals) -> String {
    format!("  {label:<22} {:>10} tokens  {:>5} runs\n", group_digits(row_totals.tokens_saved()), row_totals.runs)
}

fn totals<'a>(entries: impl Iterator<Item = &'a LogEntry>) -> Totals {
    let mut sum = Totals::default();
    entries.for_each(|entry| sum.add(entry));
    sum
}

fn by_key(entries: &[LogEntry], key: impl Fn(&LogEntry) -> String) -> BTreeMap<String, Totals> {
    let mut groups: BTreeMap<String, Totals> = BTreeMap::new();
    for entry in entries {
        groups.entry(key(entry)).or_default().add(entry);
    }
    groups
}

/// UTC date (YYYY-MM-DD) from unix seconds, by the civil-from-days formula.
pub fn day_label(unix_seconds: u64) -> String {
    let days = (unix_seconds / SECONDS_PER_DAY) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn group_digits(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(time: u64, command: &str, bytes_in: u64, bytes_out: u64) -> LogEntry {
        LogEntry { time, command: command.into(), filter: "generic".into(), bytes_in, bytes_out }
    }

    #[test]
    fn day_label_matches_known_dates() {
        assert_eq!(day_label(0), "1970-01-01");
        assert_eq!(day_label(1_798_675_200), "2026-12-31");
    }

    #[test]
    fn report_adds_up_tokens_per_command() {
        let entries = vec![entry(0, "git status", 4000, 400), entry(0, "cargo test", 8000, 0), entry(0, "git status", 400, 400)];
        let text = report(&entries);
        assert!(text.contains("Tokens saved: 2,900"));
        assert!(text.find("cargo test").unwrap() < text.find("git status").unwrap());
    }

    #[test]
    fn empty_log_says_so() {
        assert_eq!(report(&[]), "No runs logged yet.\n");
    }

    #[test]
    fn command_key_keeps_program_and_first_word_only() {
        assert_eq!(gain_log::command_key("C:/bin/git.exe status --short secret"), "git.exe status");
        assert_eq!(gain_log::command_key("ls -la /home"), "ls");
    }

    #[test]
    fn log_lines_round_trip() {
        let line = serde_json::to_string(&entry(5, "git log", 10, 2)).unwrap();
        assert_eq!(gain_log::parse_lines(&format!("{line}\nnot json\n")), vec![entry(5, "git log", 10, 2)]);
    }
}
