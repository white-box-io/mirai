//! Emmet abbreviation parser and renderer with numbering and wrap support.

pub(super) const VOID_TAGS: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];

/// Renders an Emmet abbreviation to HTML. `jsx` enables className and htmlFor attributes.
pub(crate) fn expand_abbreviation(abbreviation: &str, indent: &str, jsx: bool) -> Option<String> {
    let mut parser = Parser::new(abbreviation);
    let elements = parser.parse_list()?;
    if elements.is_empty() {
        return None;
    }
    let context = RenderContext { jsx };
    let output = render_elements_with_parent(&elements, 0, indent, &context, "");
    Some(output)
}

/// Wraps selected text in an Emmet abbreviation (not bound to a key yet).
#[allow(dead_code)]
pub(crate) fn wrap(abbreviation: &str, selected: &str, indent: &str) -> Option<String> {
    let mut parser = Parser::new(abbreviation);
    let mut elements = parser.parse_list()?;
    if elements.is_empty() {
        return None;
    }

    let lines: Vec<&str> = selected.lines().collect();
    let needs_expansion = abbreviation.ends_with('*') && !abbreviation.ends_with("*0");
    let last_digit = abbreviation.chars().rev().next();
    let has_explicit_count = last_digit.map_or(false, |c| c.is_ascii_digit());

    // Find and populate the last element
    if let Some(last_elem) = find_last_element_mut(&mut elements) {
        if needs_expansion && !has_explicit_count && lines.len() > 1 {
            // Create separate element repetitions, one per line
            let non_empty_lines: Vec<String> = lines.into_iter().filter(|line| !line.trim().is_empty()).map(|line| line.trim().to_string()).collect();
            if !non_empty_lines.is_empty() {
                last_elem.count = non_empty_lines.len();
                last_elem.wrap_lines = Some(non_empty_lines);
            }
        } else if lines.len() == 1 {
            last_elem.text = selected.to_string();
        } else if !selected.is_empty() {
            last_elem.text = selected.to_string();
        }
    }

    let context = RenderContext { jsx: false };
    let output = render_elements_with_parent(&elements, 0, indent, &context, "");
    Some(output)
}

mod parser;
use parser::*;
mod render;
use render::*;
#[cfg(test)]
mod tests;
