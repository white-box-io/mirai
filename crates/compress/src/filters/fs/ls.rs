//! `ls -l` to `mode  name  size` lines, folders first. Ported from RTK `system/ls.rs::compact_ls`.
//! Plain `ls` output is already short and is left alone.

use super::noise::is_noise_dir;
use crate::detect::CommandInfo;
use regex::Regex;
use std::sync::LazyLock;

const MAX_ENTRIES: usize = 200;

static DATE_ANCHOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s+(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{1,2}\s+(?:\d{4}|\d{2}:\d{2})\s+")
        .expect("valid ls date regex")
});

pub fn filter(output: &str, command: &CommandInfo) -> Option<String> {
    let show_all = command.has_flag('a', "all") || command.has_flag('A', "almost-all");
    let listing = parse_listing(output, show_all);
    if listing.parsed == 0 {
        return None;
    }
    Some(listing.render())
}

struct Entry {
    mode: String,
    name: String,
    size: Option<String>,
}

#[derive(Default)]
struct Listing {
    parsed: usize,
    directories: Vec<Entry>,
    files: Vec<Entry>,
    hidden: Vec<String>,
}

fn parse_listing(output: &str, show_all: bool) -> Listing {
    let mut listing = Listing::default();
    for line in output.lines() {
        if line.starts_with("total ") || line.trim().is_empty() {
            continue;
        }
        let Some(parsed) = parse_long_line(line) else {
            continue;
        };
        listing.parsed += 1;
        if !show_all && is_noise_dir(&parsed.name) {
            listing.hidden.push(format!("{}/", parsed.name));
        } else if parsed.is_directory {
            listing.directories.push(parsed.entry);
        } else {
            listing.files.push(parsed.entry);
        }
    }
    listing
}

impl Listing {
    fn render(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        for entry in &self.directories {
            lines.push(format!("{}  {}/", entry.mode, entry.name));
        }
        for entry in &self.files {
            let size = entry.size.as_deref().unwrap_or("");
            lines.push(format!("{}  {}  {size}", entry.mode, entry.name).trim_end().to_string());
        }
        let total = lines.len();
        lines.truncate(MAX_ENTRIES);
        if total > MAX_ENTRIES {
            lines.push(format!("... +{} more entries", total - MAX_ENTRIES));
        }
        if lines.is_empty() {
            lines.push("(empty)".to_string());
        }
        if !self.hidden.is_empty() {
            lines.push(format!("(hidden: {})", self.hidden.join(" ")));
        }
        lines.join("\n")
    }
}

struct ParsedLine {
    is_directory: bool,
    entry: Entry,
    name: String,
}

/// Uses the date column as an anchor: the size is the last number before it, the name follows it.
fn parse_long_line(line: &str) -> Option<ParsedLine> {
    let date = DATE_ANCHOR.find(line)?;
    let name = line[date.end()..].to_string();
    let before_date: Vec<&str> = line[..date.start()].split_whitespace().collect();
    if before_date.len() < 4 {
        return None;
    }
    let permissions = before_date[0];
    let size = before_date.iter().rev().find_map(|part| part.parse::<u64>().ok()).unwrap_or(0);
    let is_directory = permissions.starts_with('d');
    if name == "." || name == ".." {
        return None;
    }
    Some(ParsedLine {
        is_directory,
        name: name.clone(),
        entry: Entry {
            mode: permissions_to_octal(permissions)?,
            name,
            size: (!is_directory).then(|| human_size(size)),
        },
    })
}

fn human_size(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1}M", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1}K", bytes as f64 / 1024.0)
    } else {
        format!("{bytes}B")
    }
}

/// `-rw-r--r--` becomes `644`. Setuid, setgid and sticky bits become a fourth leading digit.
fn permissions_to_octal(permissions: &str) -> Option<String> {
    let bytes = permissions.as_bytes();
    if bytes.len() < 10 || !permissions.is_ascii() {
        return None;
    }
    let digit = |read: bool, write: bool, execute: bool| ((read as u32) << 2) | ((write as u32) << 1) | (execute as u32);
    let owner = digit(bytes[1] == b'r', bytes[2] == b'w', matches!(bytes[3], b'x' | b's'));
    let group = digit(bytes[4] == b'r', bytes[5] == b'w', matches!(bytes[6], b'x' | b's'));
    let other = digit(bytes[7] == b'r', bytes[8] == b'w', matches!(bytes[9], b'x' | b't'));
    let special = digit(matches!(bytes[3], b's' | b'S'), matches!(bytes[6], b's' | b'S'), matches!(bytes[9], b't' | b'T'));
    if special > 0 {
        Some(format!("{special}{owner}{group}{other}"))
    } else {
        Some(format!("{owner}{group}{other}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::parse_command;

    const LISTING: &str = "total 24\ndrwxr-xr-x  5 me me 4096 Dec  1 10:00 .\ndrwxr-xr-x 20 me me 4096 Dec  1 09:00 ..\ndrwxr-xr-x  2 me me 4096 Dec  1 10:00 src\ndrwxr-xr-x  8 me me 4096 Dec  1 10:00 node_modules\n-rw-r--r--  1 me me 1536 Nov 30  2025 Cargo.toml\n-rwxr-xr-x  1 me me   42 Dec  1 10:00 run.sh\n";

    #[::core::prelude::v1::test]
    fn compacts_long_listing_and_hides_noise() {
        let text = filter(LISTING, &parse_command("ls -l")).unwrap();
        assert_eq!(text, "755  src/\n644  Cargo.toml  1.5K\n755  run.sh  42B\n(hidden: node_modules/)");
    }

    #[::core::prelude::v1::test]
    fn show_all_keeps_noise_dirs() {
        let text = filter(LISTING, &parse_command("ls -la")).unwrap();
        assert!(text.contains("755  node_modules/"));
        assert!(!text.contains("hidden"));
    }

    #[::core::prelude::v1::test]
    fn plain_ls_is_left_alone() {
        assert!(filter("Cargo.toml\nsrc\n", &parse_command("ls")).is_none());
    }

    #[::core::prelude::v1::test]
    fn octal_modes() {
        assert_eq!(permissions_to_octal("-rw-r--r--").unwrap(), "644");
        assert_eq!(permissions_to_octal("-rwsr-xr-x").unwrap(), "4755");
    }
}
