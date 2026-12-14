use super::*;

/// Per provider and per account, from `~/.mirai/turns.jsonl`.
pub fn scorecard_json(days: u32) -> Value {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0).saturating_sub(u64::from(days) * 86_400);
    let records = agent::turn_log::read_all();
    let rows = |scores: std::collections::BTreeMap<String, agent::turn_log::Score>| -> Vec<Value> {
        scores
            .into_iter()
            .map(|(name, score)| {
                json!({
                    "name": name, "tasks": score.tasks, "turns": score.turns,
                    "successRate": (score.success_rate() * 100.0).round(), "averageSeconds": score.average_seconds().round(),
                    "fixesPerTask": (score.fixes_per_task() * 10.0).round() / 10.0, "limitedTurns": score.limited_turns,
                })
            })
            .collect()
    };
    json!({
        "days": days,
        "byProvider": rows(agent::turn_log::scorecard(&records, since, |record| record.provider.clone())),
        "byAccount": rows(agent::turn_log::scorecard(&records, since, |record| record.agent_id.clone())),
    })
}

/// Office projects: copy the files a worker may change into a local backup before it starts (no server).
pub(super) fn backup_owned_files(cwd: &str, owns: &[String]) -> Option<String> {
    let connection = office::connection_for(cwd).filter(|connection| connection.auto_backup)?;
    if owns.is_empty() {
        return None;
    }
    Some(match office::backup::backup_files(&connection, owns) {
        Ok(result) => format!("backed up {} file(s) to {}", result.copied.len(), result.folder.display()),
        Err(backup_error) => format!("backup before start failed: {backup_error}"),
    })
}

pub fn thread_diff(thread: &Thread) -> Value {
    let files: Vec<Value> = thread
        .changes
        .iter()
        .map(|change| {
            let diff: Vec<String> = change
                .lines
                .iter()
                .map(|(kind, text)| match kind {
                    DiffLineKind::Added => format!("+{text}"),
                    DiffLineKind::Removed => format!("-{text}"),
                    DiffLineKind::Context => format!(" {text}"),
                    DiffLineKind::Hunk => "@@".to_string(),
                })
                .collect();
            json!({ "path": change.path, "added": change.added, "removed": change.removed, "diff": diff.join("\n") })
        })
        .collect();
    let without_diff: Vec<&String> =
        thread.files_touched.iter().filter(|path| !thread.changes.iter().any(|change| projects::same_folder(&change.path, path))).collect();
    json!({ "threadId": thread.id, "files": files, "touchedWithoutDiff": without_diff })
}
