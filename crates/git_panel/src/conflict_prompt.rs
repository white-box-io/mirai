//! The task text handed to an agent that resolves merge conflicts.

pub fn conflict_prompt(files: &[String]) -> String {
    let list: Vec<String> = files.iter().map(|file| format!("- {file}")).collect();
    format!(
        "#brain:code\nThere is a git merge conflict in these files:\n{}\n\n\
         Resolve the git merge conflict markers (<<<<<<< ======= >>>>>>>) in these files, keeping both sides' intent; \
         run any syntax check you can (php -l for PHP); then `git add` each resolved file. \
         Do NOT commit, do NOT push, do NOT run merge/rebase --continue. Do NOT use SSH or any server. \
         Report what you chose per file.",
        list.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn prompt_lists_files_and_forbids_commit() {
        let prompt = conflict_prompt(&["a.php".into(), "src/b.rs".into()]);
        assert!(prompt.starts_with("#brain:code"));
        assert!(prompt.contains("- a.php\n- src/b.rs"));
        assert!(prompt.contains("Do NOT commit"));
        assert!(prompt.contains("Do NOT use SSH"));
    }
}
