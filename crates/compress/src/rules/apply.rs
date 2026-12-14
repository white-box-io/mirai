use super::compile::{CompiledRule, LineFilter};
use crate::text::{strip_ansi, truncate_chars};

/// Runs the rule pipeline: ansi, replace, match_output, strip/keep, truncate, head/tail, max_lines, on_empty.
pub fn apply_rule(rule: &CompiledRule, output: &str) -> String {
    let mut lines: Vec<String> = output.lines().map(|line| prepare_line(rule, line)).collect();

    if let Some(message) = short_circuit_message(rule, &lines) {
        return message;
    }
    filter_lines(rule, &mut lines);
    truncate_long_lines(rule, &mut lines);
    cut_head_and_tail(rule, &mut lines);
    cap_total_lines(rule, &mut lines);

    let result = lines.join("\n");
    match &rule.on_empty {
        Some(message) if result.trim().is_empty() => message.clone(),
        _ => result,
    }
}

fn prepare_line(rule: &CompiledRule, line: &str) -> String {
    let mut text = if rule.strip_ansi {
        strip_ansi(line).into_owned()
    } else {
        line.to_string()
    };
    for step in &rule.replace {
        text = step.pattern.replace_all(&text, step.replacement.as_str()).into_owned();
    }
    text
}

fn short_circuit_message(rule: &CompiledRule, lines: &[String]) -> Option<String> {
    if rule.match_output.is_empty() {
        return None;
    }
    let blob = lines.join("\n");
    rule.match_output
        .iter()
        .find(|step| {
            step.pattern.is_match(&blob)
                && !step.unless.as_ref().is_some_and(|unless| unless.is_match(&blob))
        })
        .map(|step| step.message.clone())
}

fn filter_lines(rule: &CompiledRule, lines: &mut Vec<String>) {
    match &rule.line_filter {
        LineFilter::Strip(set) => lines.retain(|line| !set.is_match(line)),
        LineFilter::Keep(set) => lines.retain(|line| set.is_match(line)),
        LineFilter::None => {}
    }
}

fn truncate_long_lines(rule: &CompiledRule, lines: &mut [String]) {
    let Some(max_chars) = rule.truncate_lines_at else {
        return;
    };
    for line in lines.iter_mut() {
        *line = truncate_chars(line, max_chars);
    }
}

fn cut_head_and_tail(rule: &CompiledRule, lines: &mut Vec<String>) {
    let total = lines.len();
    match (rule.head_lines, rule.tail_lines) {
        (Some(head), Some(tail)) if total > head + tail => {
            let mut kept = lines[..head].to_vec();
            kept.push(format!("... ({} lines omitted)", total - head - tail));
            kept.extend_from_slice(&lines[total - tail..]);
            *lines = kept;
        }
        (Some(head), None) if total > head => {
            lines.truncate(head);
            lines.push(format!("... ({} lines omitted)", total - head));
        }
        (None, Some(tail)) if total > tail => {
            let omitted = total - tail;
            lines.drain(..omitted);
            lines.insert(0, format!("... ({omitted} lines omitted)"));
        }
        _ => {}
    }
}

fn cap_total_lines(rule: &CompiledRule, lines: &mut Vec<String>) {
    let Some(max) = rule.max_lines else {
        return;
    };
    if lines.len() > max {
        let dropped = lines.len() - max;
        lines.truncate(max);
        lines.push(format!("... ({dropped} lines truncated)"));
    }
}
