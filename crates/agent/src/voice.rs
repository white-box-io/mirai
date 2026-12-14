//! Voice replies: one short spoken line when a worker finishes, through Windows' own speech (System.Speech).
//! Koe has no outside speak command, so Mirai uses the voice built into Windows.

/// "OpenCode 01 finished. 2 files are ready for review."
pub fn turn_sentence(agent_name: &str, failed: bool, files: usize) -> String {
    match (failed, files) {
        (true, _) => format!("{agent_name} failed."),
        (false, 0) => format!("{agent_name} finished."),
        (false, 1) => format!("{agent_name} finished. 1 file is ready for review."),
        (false, count) => format!("{agent_name} finished. {count} files are ready for review."),
    }
}

/// Only letters, digits, spaces and plain punctuation reach the speech engine.
fn speakable(text: &str) -> String {
    text.chars().filter(|character| character.is_alphanumeric() || " .,-".contains(*character)).collect()
}

/// Speaks in the background; the text goes through an environment variable, never into the script.
pub fn say(text: &str) {
    let text = speakable(text);
    if text.trim().is_empty() {
        return;
    }
    let script = "Add-Type -AssemblyName System.Speech; (New-Object System.Speech.Synthesis.SpeechSynthesizer).Speak($env:MIRAI_SAY)";
    let mut command = std::process::Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("MIRAI_SAY", text);
    crate::orchestration::hide_window(&mut command);
    let _ = command.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_and_cleaning() {
        assert_eq!(turn_sentence("Codex 2", false, 2), "Codex 2 finished. 2 files are ready for review.");
        assert_eq!(turn_sentence("Kiro", true, 3), "Kiro failed.");
        assert_eq!(speakable("a$(rm)`b; c"), "armb c");
    }
}
