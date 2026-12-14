use super::*;

/// The built-in Kaggle worker (`mini_agent.rs`): this exe in `mini-acp` mode. Only when opencode.json has a kaggle key.
pub(super) fn kaggle_mini_spec() -> Option<AgentSpec> {
    let (base_url, api_key) = crate::kaggle::current().ok()?;
    if base_url.is_empty() || api_key.is_empty() {
        return None;
    }
    Some(AgentSpec {
        id: crate::mini_agent::AGENT_ID.into(),
        provider: "kaggle".into(),
        display_name: "Kaggle mini".into(),
        command: std::env::current_exe().ok()?.to_string_lossy().into_owned(),
        args: vec!["mini-acp".into()],
        environment: Vec::new(),
        windows_user: None,
        protocol: Protocol::Acp,
        default_model: Some(crate::mini_agent::MODEL.into()),
        limit: None,
        terminal_only: false,
        cline_thinking: None,
        cline_compaction: None,
        cline_auto_approve: None,
        cline_binary_path: None,
    })
}

/// Shown when no Cline script can be found.
pub const CLINE_NOT_FOUND: &str = "Cline is not installed. Run: npm install -g cline (or set binary_path in a cline_profiles entry of agents.json)";

/// The built-in Cline worker, when the Cline CLI is installed.
pub(super) fn cline_worker_spec() -> Option<AgentSpec> {
    let script = cline_script(None)?;
    Some(AgentSpec {
        id: "cline-worker".into(),
        provider: "cline".into(),
        display_name: "Cline (worker)".into(),
        command: node_binary(),
        args: cline_worker_args(script, None, None),
        environment: Vec::new(),
        windows_user: None,
        protocol: Protocol::Acp,
        default_model: None,
        limit: None,
        terminal_only: false,
        cline_thinking: None,
        cline_compaction: None,
        cline_auto_approve: None,
        cline_binary_path: None,
    })
}

/// `<script> --acp` plus the thinking and compaction a profile asks for.
pub fn cline_worker_args(script: String, thinking: Option<&str>, compaction: Option<&str>) -> Vec<String> {
    let mut args = vec![script, "--acp".to_string()];
    args.extend(thinking.map(|level| format!("--thinking={level}")));
    args.extend(compaction.map(|mode| format!("--compaction={mode}")));
    args
}

/// The Cline JavaScript entry, run with node. A custom path wins when it exists. The npm shims on PATH
/// (`cline`, `cline.cmd`) are shell scripts node cannot run, so a PATH folder is mapped to the package behind it.
pub fn cline_script(custom_path: Option<&str>) -> Option<String> {
    if let Some(custom) = custom_path.map(PathBuf::from).filter(|path| path.exists()) {
        return Some(custom.to_string_lossy().into_owned());
    }
    npm_folders()
        .into_iter()
        .map(|folder| folder.join("node_modules").join("cline").join("bin").join("cline"))
        .find(|script| script.exists())
        .map(|script| script.to_string_lossy().into_owned())
}

/// Limits T3 recorded whose reset time is still in the future.
pub(super) fn active_limits(settings: &Value) -> std::collections::HashMap<String, AccountLimit> {
    let now = now_iso_utc();
    settings
        .get("providerLimits")
        .and_then(Value::as_array)
        .map(|limits| {
            limits
                .iter()
                .filter_map(|limit| {
                    let instance_id = text_field(limit, "instanceId")?;
                    let reset_at = text_field(limit, "resetAt")?;
                    (reset_at > now).then(|| {
                        let message = text_field(limit, "message").unwrap_or_default();
                        (instance_id, AccountLimit { reset_at, message })
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// ISO-8601 UTC "now", comparable as text with T3's `resetAt` values.
pub fn now_iso_utc() -> String {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0);
    iso_utc_from_seconds(seconds)
}

/// Unix seconds → ISO-8601 UTC text.
pub fn iso_utc_from_seconds(seconds: u64) -> String {
    let (days, day_seconds) = (seconds / 86_400, seconds % 86_400);
    let (year, month, day) = civil_from_days(days as i64);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z", day_seconds / 3600, (day_seconds % 3600) / 60, day_seconds % 60)
}

/// Days since 1970-01-01 -> (year, month, day). Howard Hinnant's algorithm.
pub(super) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
