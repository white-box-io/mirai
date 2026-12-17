//! `--bench <file>`: opens the file in a running host, waits for a formatter, then times one cold and N warm formats.

use std::path::Path;
use std::time::{Duration, Instant};

use vscode_exthost::docs::sync::DocumentSync;
use vscode_exthost::docs::uri::DocUri;
use vscode_exthost::features::formatting::{Formatting, FormattingOptions, TextEdit};
use vscode_exthost::features::registry::{Formatter, FormatterKind};
use vscode_exthost::supervisor::{Config, State, Supervisor};

const REGISTRATION_WAIT: Duration = Duration::from_secs(10);
const FORMAT_WAIT: Duration = Duration::from_secs(10);
const PREFERRED_FORMATTER: &str = "esbenp.prettier-vscode";
const DOCUMENT_VERSION: u64 = 1;

pub fn run(config: Config, file: &Path, runs: usize) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(file)?;
    let language = language_id(file)?;
    let uri = DocUri::file(&uri_path(file)?);

    let started = Instant::now();
    let mut supervisor = Supervisor::default();
    supervisor.start(config);
    let handle = supervisor.handle().ok_or_else(|| anyhow::anyhow!("the supervisor gave no host handle"))?;
    let docs = DocumentSync::new(handle.clone());
    docs.open(uri.clone(), language, &text, DOCUMENT_VERSION, false);

    let formatter = wait_for_formatter(&supervisor, language, &uri, started)?;
    println!("first registration after {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
    println!("formatter: {} (handle {}) for {language}", formatter.extension_id, formatter.handle);

    let formatting = Formatting::new(handle, docs);
    let (cold, edits) = time_format(&formatting, formatter.handle, &uri)?;
    let mut warm = Vec::with_capacity(runs);
    for _ in 0..runs {
        warm.push(time_format(&formatting, formatter.handle, &uri)?.0);
    }
    warm.sort();

    let changed = apply_edits(&text, &edits) != text;
    println!("cold: {:.1} ms", millis(cold));
    println!("warm runs: {runs}");
    println!("p50: {:.1} ms", millis(percentile(&warm, 50)));
    println!("p95: {:.1} ms", millis(percentile(&warm, 95)));
    println!("min: {:.1} ms", millis(warm[0]));
    println!("max: {:.1} ms", millis(warm[warm.len() - 1]));
    println!("edits: {}", edits.len());
    println!("result differs from input: {changed}");
    supervisor.stop();
    Ok(())
}

fn wait_for_formatter(supervisor: &Supervisor, language: &str, uri: &DocUri, started: Instant) -> anyhow::Result<Formatter> {
    let registry = supervisor.registry();
    while started.elapsed() < REGISTRATION_WAIT {
        let found = registry.lock().unwrap().formatters_for(FormatterKind::Document, language, &uri.scheme, &uri.path);
        if let Some(formatter) = pick_formatter(found) {
            return Ok(formatter);
        }
        if let State::Failed { error } = supervisor.state() {
            anyhow::bail!("the extension host failed: {error}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    anyhow::bail!("no formatter registered for {language} within {} s", REGISTRATION_WAIT.as_secs())
}

fn pick_formatter(found: Vec<Formatter>) -> Option<Formatter> {
    let prettier = found.iter().position(|formatter| formatter.extension_id.eq_ignore_ascii_case(PREFERRED_FORMATTER));
    found.into_iter().nth(prettier.unwrap_or(0))
}

fn time_format(formatting: &Formatting, provider_handle: u64, uri: &DocUri) -> anyhow::Result<(Duration, Vec<TextEdit>)> {
    let options = FormattingOptions { tab_size: 4, insert_spaces: true };
    let started = Instant::now();
    let reply = formatting.format_document(provider_handle, uri, options, DOCUMENT_VERSION);
    let edits = reply.recv_timeout(FORMAT_WAIT).map_err(|_| anyhow::anyhow!("no format reply within {} s", FORMAT_WAIT.as_secs()))??;
    Ok((started.elapsed(), edits))
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted[rank - 1]
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn language_id(file: &Path) -> anyhow::Result<&'static str> {
    let extension = file.extension().and_then(|extension| extension.to_str()).unwrap_or_default().to_ascii_lowercase();
    let language = match extension.as_str() {
        "js" => "javascript",
        "jsx" => "javascriptreact",
        "ts" => "typescript",
        "tsx" => "typescriptreact",
        "json" => "json",
        "css" => "css",
        "scss" => "scss",
        "html" => "html",
        "md" => "markdown",
        "php" => "php",
        "yaml" | "yml" => "yaml",
        other => anyhow::bail!("no language id known for extension .{other}"),
    };
    Ok(language)
}

/// `C:\proj\a.js` becomes `/c:/proj/a.js`, the way a file URI has it.
fn uri_path(file: &Path) -> anyhow::Result<String> {
    let full = std::fs::canonicalize(file)?.to_string_lossy().replace('\\', "/");
    let full = full.strip_prefix("//?/").unwrap_or(&full).to_owned();
    let has_drive = full.as_bytes().get(1) == Some(&b':');
    if !has_drive {
        return Ok(full);
    }
    Ok(format!("/{}{}", full[..1].to_ascii_lowercase(), &full[1..]))
}

fn apply_edits(text: &str, edits: &[TextEdit]) -> String {
    let line_starts = line_start_offsets(text);
    let mut ranges: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|edit| (offset_of(text, &line_starts, edit.range.start.line, edit.range.start.character), offset_of(text, &line_starts, edit.range.end.line, edit.range.end.character), edit.text.as_str()))
        .collect();
    ranges.sort_by_key(|range| std::cmp::Reverse(range.0));
    let mut result = text.to_owned();
    for (start, end, replacement) in ranges {
        result.replace_range(start..end, replacement);
    }
    result
}

fn line_start_offsets(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(index, _)| index + 1));
    starts
}

fn offset_of(text: &str, line_starts: &[usize], line: u32, character: u32) -> usize {
    let Some(&line_start) = line_starts.get(line as usize) else { return text.len() };
    let mut units = 0u32;
    for (index, ch) in text[line_start..].char_indices() {
        if units >= character || ch == '\n' {
            return line_start + index;
        }
        units += ch.len_utf16() as u32;
    }
    text.len()
}
