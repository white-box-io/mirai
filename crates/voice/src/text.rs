//! Turns a markdown reply into plain words to say aloud: no code blocks, links as their label, no markup marks.

pub fn plain_speech(markdown: &str) -> String {
    let mut spoken = Vec::new();
    let mut in_code = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let line = line.trim().trim_start_matches(['#', '>', '-', '*', ' ']);
        let line = strip_links(line).replace(['`', '*', '_'], "");
        if !line.trim().is_empty() {
            spoken.push(line.trim().to_string());
        }
    }
    spoken.join(". ").replace("..", ".")
}

/// `[label](url)` becomes `label`; a bare `http…` word is dropped.
fn strip_links(line: &str) -> String {
    let mut result = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find("](").map(|offset| open + offset) else { break };
        let Some(end) = rest[close..].find(')').map(|offset| close + offset) else { break };
        result.push_str(&rest[..open]);
        result.push_str(&rest[open + 1..close]);
        rest = &rest[end + 1..];
    }
    result.push_str(rest);
    result.split_whitespace().filter(|word| !word.starts_with("http")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_code_and_marks() {
        let reply = "# Done\nI changed `foo`.\n```rust\nfn main() {}\n```\n- see [the docs](https://x.y/z) now";
        assert_eq!(plain_speech(reply), "Done. I changed foo. see the docs now");
    }

    #[test]
    fn empty_stays_empty() {
        assert_eq!(plain_speech("```\ncode\n```"), "");
    }
}
