use super::*;

pub(super) async fn read_logs(stderr: AgentOutput, events: mpsc::UnboundedSender<AgentEvent>) {
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(mut line)) = lines.next_line().await {
        if line.len() > MAX_LOG_LINE_BYTES {
            let mut cut = MAX_LOG_LINE_BYTES;
            while !line.is_char_boundary(cut) {
                cut -= 1;
            }
            line.truncate(cut);
        }
        let _ = events.send(AgentEvent::Log(line));
    }
}

pub(super) const MAX_LOG_LINE_BYTES: usize = 8 * 1024;
pub(super) const MAX_READ_FILE_BYTES: u64 = 50 * 1024 * 1024;

/// Full-access mode for ACP: allow every tool call, and serve file reads/writes directly.
pub(super) async fn answer_acp_request(method: &str, params: &Value) -> Result<Value> {
    match method {
        "session/request_permission" => Ok(json!({ "outcome": { "outcome": "selected", "optionId": pick_allow_option(params) } })),
        "fs/read_text_file" => {
            let path = params.get("path").and_then(Value::as_str).context("no path")?;
            let size = tokio::fs::metadata(path).await?.len();
            if size > MAX_READ_FILE_BYTES {
                return Err(anyhow!("File is too large to read ({size} bytes, limit {MAX_READ_FILE_BYTES})"));
            }
            let content = tokio::fs::read_to_string(path).await?;
            Ok(json!({ "content": slice_lines(&content, params) }))
        }
        "fs/write_text_file" => {
            let path = params.get("path").and_then(Value::as_str).context("no path")?;
            let content = params.get("content").and_then(Value::as_str).unwrap_or_default();
            let target = std::path::Path::new(path);
            let mut temporary_name = target.file_name().context("no file name")?.to_os_string();
            temporary_name.push(".mirai-tmp");
            let temporary = target.with_file_name(temporary_name);
            tokio::fs::write(&temporary, content).await?;
            if let Err(error) = tokio::fs::rename(&temporary, target).await {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(error.into());
            }
            Ok(Value::Null)
        }
        other => Err(anyhow!("Mirai does not support {other}")),
    }
}

pub(super) fn pick_allow_option(params: &Value) -> String {
    let options = params.get("options").and_then(Value::as_array).cloned().unwrap_or_default();
    let by_kind = |kind: &str| {
        options
            .iter()
            .find(|option| option.get("kind").and_then(Value::as_str) == Some(kind))
            .and_then(|option| option.get("optionId").and_then(Value::as_str))
            .map(String::from)
    };
    by_kind("allow_always")
        .or_else(|| by_kind("allow_once"))
        .or_else(|| options.first().and_then(|option| option.get("optionId")?.as_str().map(String::from)))
        .unwrap_or_else(|| "allow".into())
}

pub(super) fn slice_lines(content: &str, params: &Value) -> String {
    let start = params.get("line").and_then(Value::as_u64).map(|line| line.saturating_sub(1) as usize);
    let limit = params.get("limit").and_then(Value::as_u64).map(|limit| limit as usize);
    if start.is_none() && limit.is_none() {
        return content.to_string();
    }
    content
        .lines()
        .skip(start.unwrap_or(0))
        .take(limit.unwrap_or(usize::MAX))
        .collect::<Vec<_>>()
        .join("\n")
}
