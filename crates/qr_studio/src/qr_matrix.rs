//! The modules of a QR code, with room cleared for a logo.

use qrcode::{Color, EcLevel, QrCode};

#[derive(Clone, Debug)]
pub struct QrMatrix {
    pub size: usize,
    dark: Vec<bool>,
    pub level: EcLevel,
}

impl QrMatrix {
    pub fn is_dark(&self, column: usize, row: usize) -> bool {
        self.dark[row * self.size + column]
    }

    /// Side of the logo hole in modules, so the logo sits on whole modules.
    pub fn logo_side_modules(&self, scale: f32) -> usize {
        let side = (self.size as f32 * scale).round() as usize;
        let side = side.max(1);
        if (self.size - side) % 2 == 1 { side + 1 } else { side }
    }

    /// Switch off the modules behind the logo.
    pub fn clear_centre(&mut self, scale: f32) {
        let side = self.logo_side_modules(scale);
        let start = (self.size - side.min(self.size)) / 2;
        for row in start..start + side {
            for column in start..start + side {
                self.dark[row * self.size + column] = false;
            }
        }
    }
}

pub fn level_name(level: EcLevel) -> &'static str {
    match level {
        EcLevel::L => "Low",
        EcLevel::M => "Medium",
        EcLevel::Q => "Quartile",
        EcLevel::H => "High",
    }
}

/// With a logo the level is High. Without, the highest level that still fits the data, from High down.
pub fn encode(data: &str, with_logo: bool) -> Result<QrMatrix, String> {
    if data.is_empty() {
        return Err("Nothing to encode yet".into());
    }
    let levels: &[EcLevel] = if with_logo { &[EcLevel::H] } else { &[EcLevel::H, EcLevel::Q, EcLevel::M, EcLevel::L] };
    for level in levels {
        if let Ok(code) = QrCode::with_error_correction_level(data.as_bytes(), *level) {
            let size = code.width();
            let dark = code.to_colors().into_iter().map(|color| color == Color::Dark).collect();
            return Ok(QrMatrix { size, dark, level: *level });
        }
    }
    Err("Too much data for one QR code".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_gets_high_level() {
        let matrix = encode("hello", false).unwrap();
        assert_eq!(matrix.level, EcLevel::H);
        assert_eq!(matrix.size, 21);
    }

    #[test]
    fn logo_forces_high_and_clears_centre() {
        let mut matrix = encode("https://example.com/a-link", true).unwrap();
        assert_eq!(matrix.level, EcLevel::H);
        matrix.clear_centre(0.25);
        let middle = matrix.size / 2;
        assert!(!matrix.is_dark(middle, middle));
    }

    #[test]
    fn impossible_data_is_an_error() {
        assert!(encode(&"x".repeat(5000), false).is_err());
        assert!(encode("", false).is_err());
    }
}
