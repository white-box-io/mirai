/// What goes to disk. Sessions are not saved: agents restart, so the chat is carried instead.
/// Agents write the same Windows path in different ways ("/F:/a/b", "f:\a\b"). Make them one.
pub(super) fn normalize_path(path: &str) -> String {
    let decoded = percent_decode(path.strip_prefix("file:///").unwrap_or(path));
    let trimmed = decoded.as_str();
    let trimmed = trimmed.strip_prefix('/').filter(|rest| rest.as_bytes().get(1) == Some(&b':')).unwrap_or(trimmed);
    let mut normalized = trimmed.replace('/', "\\");
    if normalized.as_bytes().get(1) == Some(&b':') {
        normalized[..1].make_ascii_uppercase();
    }
    normalized
}

/// "%3A" -> ":" and so on, for file URIs.
pub(super) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok()).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[index], hex) {
            (b'%', Some(value)) => {
                decoded.push(value);
                index += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The standard rule lines every worker prompt starts with: never a useful title.
pub(super) const RULE_LINE_STARTS: [&str; 7] = ["do not use ssh", "do not ask", "skip any vs code", "answer every section", "max ", "ignore the psreadline", "do not edit any file"];

pub(super) fn is_rule_line(line: &str) -> bool {
    let lower = line.to_lowercase();
    RULE_LINE_STARTS.iter().any(|start| lower.starts_with(start))
}

/// First real line of the prompt, without `#brain:` / `#recipe:` tags, the standard rule lines or a "Task:" label.
pub(super) fn title_from_prompt(prompt: &str) -> String {
    let is_tag = |word: &str| word.starts_with("#brain:") || word.starts_with("#recipe:");
    let first_line = prompt
        .lines()
        .map(|line| line.split_whitespace().filter(|word| !is_tag(word)).collect::<Vec<_>>().join(" "))
        .find(|line| !line.is_empty() && !is_rule_line(line))
        .unwrap_or_else(|| "New thread".into());
    let without_label = first_line.strip_prefix("Task:").map(str::trim).unwrap_or(&first_line);
    const TITLE_CHARS: usize = 80;
    if without_label.chars().count() <= TITLE_CHARS {
        return without_label.to_string();
    }
    let cut: String = without_label.chars().take(TITLE_CHARS).collect();
    format!("{}…", cut.trim_end())
}
