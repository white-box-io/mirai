//! Which steps the tour shows and how the step counter reads. No drawing here.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Welcome,
    Agents,
    Import,
    Appearance,
    Ready,
}

const ALL_STEPS: [Step; 5] = [Step::Welcome, Step::Agents, Step::Import, Step::Appearance, Step::Ready];

/// The steps this run shows: the import step only when there is something to bring in.
pub(super) fn visible_steps(offer_import: bool) -> Vec<Step> {
    ALL_STEPS.into_iter().filter(|step| *step != Step::Import || offer_import).collect()
}

pub(super) fn next_step(steps: &[Step], current: Step) -> Step {
    let position = position_of(current);
    steps.iter().copied().find(|step| position_of(*step) > position).unwrap_or(Step::Ready)
}

pub(super) fn previous_step(steps: &[Step], current: Step) -> Step {
    let position = position_of(current);
    steps.iter().copied().rev().find(|step| position_of(*step) < position).unwrap_or(Step::Welcome)
}

fn position_of(step: Step) -> usize {
    ALL_STEPS.iter().position(|candidate| *candidate == step).unwrap_or(0)
}

/// "01" for the first step, "02" for the second.
pub(super) fn step_number(steps: &[Step], current: Step) -> String {
    let index = steps.iter().position(|step| *step == current).unwrap_or(0);
    format!("{:02}", index + 1)
}

/// "05" for five steps.
pub(super) fn step_total(steps: &[Step]) -> String {
    format!("{:02}", steps.len())
}

/// Counts up to ten read as words ("seven"); larger ones stay digits.
pub(super) fn number_word(count: usize) -> String {
    const WORDS: [&str; 10] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    match count {
        1..=10 => WORDS[count - 1].to_string(),
        _ => count.to_string(),
    }
}

pub(super) fn capitalize(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + letters.as_str(),
        None => String::new(),
    }
}

/// "Claude, Codex, Antigravity and four more" like Synara's welcome line.
pub(super) fn agent_list(names: &[&str]) -> String {
    let shown: Vec<&str> = names.iter().copied().take(3).collect();
    let more = names.len().saturating_sub(shown.len());
    if more > 0 { format!("{} and {} more", shown.join(", "), number_word(more)) } else { shown.join(", ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_step_is_left_out_when_nothing_to_import() {
        assert_eq!(visible_steps(false), vec![Step::Welcome, Step::Agents, Step::Appearance, Step::Ready]);
        assert_eq!(visible_steps(true).len(), 5);
    }

    #[test]
    fn navigation_skips_missing_steps() {
        let steps = visible_steps(false);
        assert_eq!(next_step(&steps, Step::Agents), Step::Appearance);
        assert_eq!(previous_step(&steps, Step::Appearance), Step::Agents);
        assert_eq!(next_step(&steps, Step::Ready), Step::Ready);
        assert_eq!(previous_step(&steps, Step::Welcome), Step::Welcome);
    }

    #[test]
    fn counter_is_two_digits() {
        let steps = visible_steps(true);
        assert_eq!(step_number(&steps, Step::Agents), "02");
        assert_eq!(step_total(&steps), "05");
    }

    #[test]
    fn words_and_lists() {
        assert_eq!(number_word(7), "seven");
        assert_eq!(number_word(12), "12");
        assert_eq!(capitalize("seven"), "Seven");
        assert_eq!(agent_list(&["A", "B", "C", "D", "E"]), "A, B, C and two more");
        assert_eq!(agent_list(&["A", "B"]), "A, B");
    }
}
