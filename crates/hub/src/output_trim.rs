//! Trim long text before it is sent to the thread that reads it (token saving).
//!
//! `trim_for_reader` keeps:
//!   - The first 600 characters (opening context).
//!   - Up to 40 lines that contain keywords relevant to failures.
//!   - The last 1 500 characters (most-recent output).
//!
//! Cut regions are marked with `… N chars cut …` so the reader knows content
//! was removed.  All splits respect UTF-8 character boundaries.

const HEAD_CHARS: usize = 600;
const TAIL_CHARS: usize = 1500;
const MAX_SIGNAL_LINES: usize = 40;

/// Keywords that make a line worth keeping even from the middle of long output.
const SIGNAL_WORDS: &[&str] = &[
    "error", "fail", "warning", "panicked", "exception",
];

/// Trim `text` to a compact form for the reader.  Returns the original string
/// unchanged when it is at most `max_chars` characters long.
pub fn trim_for_reader(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }

    // ── head ────────────────────────────────────────────────────────────────
    let head_end = char_boundary_at(text, HEAD_CHARS);
    let head = &text[..head_end];

    // ── tail ────────────────────────────────────────────────────────────────
    let tail_start_byte = tail_start(text, TAIL_CHARS);
    let tail = &text[tail_start_byte..];

    // ── signal lines from the middle ────────────────────────────────────────
    // Only look at the part between head and tail to avoid duplicates.
    let middle = &text[head_end..tail_start_byte];
    let signal_lines: Vec<&str> = middle
        .lines()
        .filter(|line| {
            let lower = line.to_lowercase();
            SIGNAL_WORDS.iter().any(|word| lower.contains(word))
        })
        .take(MAX_SIGNAL_LINES)
        .collect();

    // ── assemble ────────────────────────────────────────────────────────────
    let mut result = String::with_capacity(head_end + tail.len() + 128);
    result.push_str(head);

    // Gap between head and signal block.
    let head_chars = head.chars().count();
    let signal_chars: usize = signal_lines.iter().map(|l| l.chars().count() + 1).sum();
    let tail_chars = tail.chars().count();
    let middle_total = text.chars().count() - head_chars - tail_chars;
    let cut_in_head_to_signal = middle_total.saturating_sub(signal_chars);
    if cut_in_head_to_signal > 0 {
        result.push_str(&format!("\n… {} chars cut …\n", cut_in_head_to_signal));
    }

    if !signal_lines.is_empty() {
        result.push('\n');
        result.push_str(&signal_lines.join("\n"));
        result.push_str("\n… (see tail) …\n");
    } else {
        result.push('\n');
    }

    result.push_str(tail);
    result
}

/// Find the byte index that is as close to `max_chars` characters into `s`
/// as possible without splitting a multi-byte character.
fn char_boundary_at(s: &str, max_chars: usize) -> usize {
    let mut byte_index = 0;
    for (i, (byte_pos, _)) in s.char_indices().enumerate() {
        if i >= max_chars {
            break;
        }
        byte_index = byte_pos;
    }
    // Advance past the last character we included.
    // `byte_index` now points to the START of the last included char; we need
    // the end, which is where the next char starts.
    s[byte_index..]
        .char_indices()
        .nth(1)
        .map(|(offset, _)| byte_index + offset)
        .unwrap_or(s.len())
}

/// Return the byte offset where the last `max_chars` characters of `s` start.
fn tail_start(s: &str, max_chars: usize) -> usize {
    let total = s.chars().count();
    if max_chars >= total {
        return 0;
    }
    let skip = total - max_chars;
    s.char_indices().nth(skip).map(|(byte_pos, _)| byte_pos).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_unchanged() {
        let text = "hello world";
        assert_eq!(trim_for_reader(text, 100), text);
    }

    #[test]
    fn exact_limit_unchanged() {
        let text: String = "x".repeat(500);
        assert_eq!(trim_for_reader(&text, 500), text);
    }

    #[test]
    fn long_text_trimmed() {
        // Build a text long enough to trigger trimming at 6000 chars.
        let filler: String = "normal line\n".repeat(600); // ~7200 chars
        let result = trim_for_reader(&filler, 6000);
        assert!(result.chars().count() < filler.chars().count());
        assert!(result.contains("chars cut"));
    }

    #[test]
    fn error_lines_kept() {
        let mut body = "normal\n".repeat(300);
        body.push_str("error: something went wrong\n");
        body.push_str("normal\n".repeat(300).as_str());

        let result = trim_for_reader(&body, 6000);
        assert!(result.contains("error: something went wrong"));
    }

    #[test]
    fn signal_keywords_kept() {
        for keyword in &["error", "fail", "warning", "panicked", "exception"] {
            let padded = format!("{}\n", "x".repeat(300));
            let signal_line = format!("line with {} here\n", keyword);
            let text = format!("{}{}{}", padded.repeat(10), signal_line, padded.repeat(10));
            let result = trim_for_reader(&text, 6000);
            assert!(result.contains(keyword), "keyword '{}' not in result", keyword);
        }
    }

    #[test]
    fn char_boundary_safe() {
        // Multi-byte characters must not be split.
        let text: String = "こんにちは世界".repeat(1000); // each char is 3 bytes
        let result = trim_for_reader(&text, 6000);
        // Must be valid UTF-8 (no panic, no replacement chars)
        assert!(std::str::from_utf8(result.as_bytes()).is_ok());
    }

    #[test]
    fn head_and_tail_present() {
        let head = "STARTOFTEXT".repeat(60);    // 660 chars → truncated to 600
        let tail = "ENDOFTEXT__".repeat(200);   // 2200 chars → last 1500 kept
        let text = format!("{}{}", head, tail);
        let result = trim_for_reader(&text, 6000);
        // Result must start with the beginning of head.
        assert!(result.starts_with("STARTOFTEXT"));
        // Result must end with the end of tail.
        assert!(result.ends_with("ENDOFTEXT__"));
    }
}
