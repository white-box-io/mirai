//! The QR code of a text as rows of dark runs, so the dialog draws a few wide bars instead of thousands of squares.

use qrcode::{Color, QrCode};

const MAX_TEXT_BYTES: usize = 1200;

pub(super) struct QrRows {
    pub width: usize,
    /// For each row, the (start, length) of every run of dark modules.
    pub rows: Vec<Vec<(usize, usize)>>,
}

fn dark_runs(row: &[Color]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for (index, color) in row.iter().enumerate() {
        match (color == &Color::Dark, start) {
            (true, None) => start = Some(index),
            (false, Some(from)) => {
                runs.push((from, index - from));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        runs.push((from, row.len() - from));
    }
    runs
}

pub(super) fn qr_rows(text: &str) -> Result<QrRows, String> {
    if text.len() > MAX_TEXT_BYTES {
        return Err("This address is too long for a QR code".to_string());
    }
    let code = QrCode::new(text.as_bytes()).map_err(|error| error.to_string())?;
    let width = code.width();
    let colors = code.to_colors();
    Ok(QrRows { width, rows: colors.chunks(width).map(dark_runs).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn runs_join_neighbouring_dark_modules() {
        use Color::{Dark, Light};
        assert_eq!(dark_runs(&[Dark, Dark, Light, Dark, Light, Dark, Dark]), vec![(0, 2), (3, 1), (5, 2)]);
        assert!(dark_runs(&[Light, Light]).is_empty());
    }

    #[::core::prelude::v1::test]
    fn a_short_address_makes_a_square_code() {
        let code = qr_rows("https://example.com/").expect("qr");
        assert_eq!(code.rows.len(), code.width);
        assert!(code.width >= 21);
        assert!(code.rows.iter().all(|row| row.iter().all(|(start, length)| start + length <= code.width)));
    }

    #[::core::prelude::v1::test]
    fn a_huge_address_is_refused() {
        assert!(qr_rows(&"a".repeat(MAX_TEXT_BYTES + 1)).is_err());
    }
}
