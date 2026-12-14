//! Print marks: 3 mm bleed and crop marks around the trim box.

use crate::render::xml::number;

pub const BLEED_MM: f32 = 3.0;
/// Room around the trim box for the marks.
pub const MARK_MARGIN_MM: f32 = 10.0;
const MARK_LENGTH_MM: f32 = 5.0;

/// Eight thin lines at the four corners, starting outside the bleed.
pub fn crop_marks(width: f32, height: f32) -> String {
    let start = BLEED_MM + 0.5;
    let end = start + MARK_LENGTH_MM;
    let mut lines = String::new();
    for (x, y, x_dir, y_dir) in [(0.0, 0.0, -1.0, -1.0), (width, 0.0, 1.0, -1.0), (0.0, height, -1.0, 1.0), (width, height, 1.0, 1.0)] {
        lines.push_str(&line(x + x_dir * start, y, x + x_dir * end, y));
        lines.push_str(&line(x, y + y_dir * start, x, y + y_dir * end));
    }
    lines
}

fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> String {
    format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#000000\" stroke-width=\"0.25\"/>", number(x1), number(y1), number(x2), number(y2))
}
