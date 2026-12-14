//! Pure math for the diff view's change map: marks on the strip, viewport box, click to scroll, next/previous change.

use office::side_by_side::RowKind;

/// A run of changed rows as fractions (0..1) of the whole diff height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StripMark {
    pub top: f32,
    pub height: f32,
    pub kind: RowKind,
}

pub(crate) fn strip_marks(kinds: &[RowKind]) -> Vec<StripMark> {
    let total = kinds.len().max(1) as f32;
    let mut marks = Vec::new();
    let mut run_start = 0;
    while run_start < kinds.len() {
        let kind = kinds[run_start];
        let run_len = kinds[run_start..].iter().take_while(|next| **next == kind).count();
        if kind != RowKind::Same {
            marks.push(StripMark { top: run_start as f32 / total, height: run_len as f32 / total, kind });
        }
        run_start += run_len;
    }
    marks
}

/// First row of every group of neighbouring changed rows.
pub(crate) fn hunk_starts(kinds: &[RowKind]) -> Vec<usize> {
    (0..kinds.len()).filter(|&row| kinds[row] != RowKind::Same && (row == 0 || kinds[row - 1] == RowKind::Same)).collect()
}

/// The row "next" and "previous" count from: the last jump while it is still on screen, else the top row.
pub(crate) fn reference_row(last_jump: Option<usize>, top_row: usize, visible_rows: usize) -> usize {
    match last_jump {
        Some(row) if row >= top_row && row < top_row + visible_rows => row,
        _ => top_row,
    }
}

pub(crate) fn next_hunk(starts: &[usize], row: usize) -> Option<usize> {
    starts.iter().copied().find(|&start| start > row)
}

pub(crate) fn previous_hunk(starts: &[usize], row: usize) -> Option<usize> {
    starts.iter().copied().rev().find(|&start| start < row)
}

/// The viewport box on the strip as (top, height) fractions. Everything fits: the box fills the strip.
pub(crate) fn viewport_box(scroll_top: f32, viewport_height: f32, content_height: f32) -> (f32, f32) {
    if content_height <= viewport_height || content_height <= 0. {
        return (0., 1.);
    }
    (scroll_top / content_height, viewport_height / content_height)
}

/// Scroll top that centres the viewport on a click at `click_fraction` (0..1) down the strip.
pub(crate) fn scroll_top_for_click(click_fraction: f32, viewport_height: f32, content_height: f32) -> f32 {
    let furthest = (content_height - viewport_height).max(0.);
    (click_fraction.clamp(0., 1.) * content_height - viewport_height / 2.).clamp(0., furthest)
}

#[cfg(test)]
mod tests {
    use super::{RowKind::*, *};

    #[test]
    fn marks_group_neighbouring_rows_of_one_kind() {
        let kinds = [Same, Added, Added, Same, Removed, Modified, Modified, Same];
        let marks = strip_marks(&kinds);
        assert_eq!(marks.len(), 3);
        assert_eq!(marks[0], StripMark { top: 0.125, height: 0.25, kind: Added });
        assert_eq!(marks[1], StripMark { top: 0.5, height: 0.125, kind: Removed });
        assert_eq!(marks[2], StripMark { top: 0.625, height: 0.25, kind: Modified });
    }

    #[test]
    fn no_changes_means_no_marks() {
        assert!(strip_marks(&[Same, Same]).is_empty());
        assert!(strip_marks(&[]).is_empty());
    }

    #[test]
    fn hunks_start_where_a_change_follows_unchanged_rows() {
        let kinds = [Added, Removed, Same, Same, Modified, Same, Added];
        assert_eq!(hunk_starts(&kinds), vec![0, 4, 6]);
    }

    #[test]
    fn next_and_previous_skip_the_current_row() {
        let starts = [2, 10, 20];
        assert_eq!(next_hunk(&starts, 10), Some(20));
        assert_eq!(next_hunk(&starts, 20), None);
        assert_eq!(previous_hunk(&starts, 10), Some(2));
        assert_eq!(previous_hunk(&starts, 2), None);
    }

    #[test]
    fn reference_row_keeps_a_visible_jump() {
        assert_eq!(reference_row(Some(12), 5, 20), 12);
        assert_eq!(reference_row(Some(40), 5, 20), 5);
        assert_eq!(reference_row(None, 5, 20), 5);
    }

    #[test]
    fn viewport_box_follows_the_scroll() {
        assert_eq!(viewport_box(0., 100., 50.), (0., 1.));
        assert_eq!(viewport_box(100., 100., 400.), (0.25, 0.25));
    }

    #[test]
    fn click_centres_the_viewport_and_stays_inside() {
        assert_eq!(scroll_top_for_click(0.5, 100., 1000.), 450.);
        assert_eq!(scroll_top_for_click(0., 100., 1000.), 0.);
        assert_eq!(scroll_top_for_click(1., 100., 1000.), 900.);
        assert_eq!(scroll_top_for_click(0.5, 100., 80.), 0.);
    }
}
