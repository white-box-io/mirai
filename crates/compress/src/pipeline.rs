use crate::detect::{CommandInfo, parse_command};
use crate::guard::is_acceptable;
use crate::{filters, generic, rules, text};

pub struct Outcome {
    pub text: String,
    pub filter: &'static str,
}

/// Tries the command filter, then a TOML rule, then the generic filter. First acceptable result wins.
pub fn run(command: &str, output: &str, exit_code: Option<i32>) -> Option<Outcome> {
    let cleaned = text::clean(output);
    let info = parse_command(command);
    let accept = |text: &String| is_acceptable(output, text, exit_code);

    if let Some(outcome) = try_native(&info, &cleaned).filter(|outcome| accept(&outcome.text)) {
        return Some(outcome);
    }
    if let Some(outcome) = try_rule(&info, &cleaned).filter(|outcome| accept(&outcome.text)) {
        return Some(outcome);
    }
    let generic_text = generic::compress_generic(&cleaned);
    accept(&generic_text).then_some(Outcome { text: generic_text, filter: "generic" })
}

fn try_native(info: &CommandInfo, cleaned: &str) -> Option<Outcome> {
    let native = filters::pick(info)?;
    let text = (native.run)(cleaned, info)?;
    Some(Outcome { text, filter: native.name })
}

fn try_rule(info: &CommandInfo, cleaned: &str) -> Option<Outcome> {
    if info.is_empty() {
        return None;
    }
    let rule = rules::find_builtin_rule(&info.normalized())?;
    Some(Outcome { text: rules::apply_rule(rule, cleaned), filter: rule.name.as_str() })
}
