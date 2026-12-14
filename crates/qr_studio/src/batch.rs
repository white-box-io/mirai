//! Batch QR: a pasted list of links becomes one sticker each.

use crate::document::{Document, Layout};

/// One link per non-empty line.
pub fn parse_links(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect()
}

/// Puts the document on a sticker sheet (keeping rows and columns when it already is one) and sets the links.
pub fn apply_batch(document: &mut Document, text: &str) -> usize {
    let links = parse_links(text);
    if !links.is_empty() && !matches!(document.layout, Layout::Sticker { .. }) {
        document.layout = Layout::Sticker { rows: 4, columns: 2 };
    }
    let count = links.len();
    document.batch = links;
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_lines_are_skipped() {
        assert_eq!(parse_links("a.com\n\n  b.com  \r\n"), vec!["a.com", "b.com"]);
    }

    #[test]
    fn batch_switches_to_sticker_layout() {
        let mut document = Document::starter();
        assert_eq!(apply_batch(&mut document, "x.com\ny.com"), 2);
        assert_eq!(document.layout, Layout::Sticker { rows: 4, columns: 2 });
        apply_batch(&mut document, "");
        assert!(document.batch.is_empty());
    }
}
