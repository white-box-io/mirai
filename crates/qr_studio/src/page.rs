//! Paper sizes and units. Everything is stored in millimetres; px means CSS pixels at 96 DPI.

use serde::{Deserialize, Serialize};

pub const MM_PER_INCH: f32 = 25.4;
pub const PX_PER_INCH: f32 = 96.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Unit {
    #[default]
    Mm,
    Px,
    Inch,
}

impl Unit {
    pub const ALL: [Unit; 3] = [Unit::Mm, Unit::Px, Unit::Inch];

    pub fn label(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Px => "px",
            Unit::Inch => "in",
        }
    }

    pub fn to_mm(self, value: f32) -> f32 {
        match self {
            Unit::Mm => value,
            Unit::Px => value * MM_PER_INCH / PX_PER_INCH,
            Unit::Inch => value * MM_PER_INCH,
        }
    }

    pub fn from_mm(self, millimetres: f32) -> f32 {
        match self {
            Unit::Mm => millimetres,
            Unit::Px => millimetres * PX_PER_INCH / MM_PER_INCH,
            Unit::Inch => millimetres / MM_PER_INCH,
        }
    }

    /// A number as typed in an input: whole numbers for mm and px, two decimals for inches.
    pub fn format(self, millimetres: f32) -> String {
        let value = self.from_mm(millimetres);
        match self {
            Unit::Inch => trim_zeros(format!("{value:.2}")),
            _ => format!("{}", value.round() as i64),
        }
    }
}

fn trim_zeros(text: String) -> String {
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PaperSize {
    A4,
    A5,
    A6,
    Letter,
    Custom,
}

impl PaperSize {
    pub const ALL: [PaperSize; 5] = [PaperSize::A4, PaperSize::A5, PaperSize::A6, PaperSize::Letter, PaperSize::Custom];

    pub fn label(self) -> &'static str {
        match self {
            PaperSize::A4 => "A4",
            PaperSize::A5 => "A5",
            PaperSize::A6 => "A6",
            PaperSize::Letter => "Letter",
            PaperSize::Custom => "Custom",
        }
    }

    /// Portrait size in mm. Custom has no fixed size.
    fn portrait_mm(self) -> Option<(f32, f32)> {
        match self {
            PaperSize::A4 => Some((210.0, 297.0)),
            PaperSize::A5 => Some((148.0, 210.0)),
            PaperSize::A6 => Some((105.0, 148.0)),
            PaperSize::Letter => Some((215.9, 279.4)),
            PaperSize::Custom => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Page {
    pub size: PaperSize,
    pub orientation: Orientation,
    /// Custom paper in mm, as entered (before orientation).
    pub custom_width_mm: f32,
    pub custom_height_mm: f32,
    /// The unit the size is shown and typed in.
    #[serde(default)]
    pub unit: Unit,
}

impl Page {
    pub fn new(size: PaperSize, orientation: Orientation) -> Self {
        Self { size, orientation, custom_width_mm: 100.0, custom_height_mm: 100.0, unit: Unit::Mm }
    }

    pub fn custom(width_mm: f32, height_mm: f32) -> Self {
        Self { size: PaperSize::Custom, custom_width_mm: width_mm, custom_height_mm: height_mm, ..Self::new(PaperSize::Custom, Orientation::Portrait) }
    }

    /// Width and height in mm with the orientation applied.
    pub fn dimensions_mm(&self) -> (f32, f32) {
        let (width, height) = self.size.portrait_mm().unwrap_or((self.custom_width_mm.max(10.0), self.custom_height_mm.max(10.0)));
        match self.orientation {
            Orientation::Landscape if width < height => (height, width),
            Orientation::Portrait if self.size != PaperSize::Custom && width > height => (height, width),
            _ => (width, height),
        }
    }

    /// For example "210 × 297 mm" or "8.27 × 11.69 in".
    pub fn label(&self) -> String {
        let (width, height) = self.dimensions_mm();
        format!("{} × {} {}", self.unit.format(width), self.unit.format(height), self.unit.label())
    }

    pub fn set_custom_in_unit(&mut self, width: f32, height: f32) {
        self.size = PaperSize::Custom;
        self.custom_width_mm = self.unit.to_mm(width).clamp(10.0, 2000.0);
        self.custom_height_mm = self.unit.to_mm(height).clamp(10.0, 2000.0);
    }
}

impl Default for Page {
    fn default() -> Self {
        Self::new(PaperSize::A4, Orientation::Portrait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_dimensions_follow_orientation() {
        assert_eq!(Page::new(PaperSize::A4, Orientation::Portrait).dimensions_mm(), (210.0, 297.0));
        assert_eq!(Page::new(PaperSize::A4, Orientation::Landscape).dimensions_mm(), (297.0, 210.0));
        assert_eq!(Page::new(PaperSize::A5, Orientation::Landscape).dimensions_mm(), (210.0, 148.0));
    }

    #[test]
    fn custom_size_keeps_entered_order_and_clamps() {
        let mut page = Page::custom(85.0, 55.0);
        assert_eq!(page.dimensions_mm(), (85.0, 55.0));
        page.unit = Unit::Inch;
        page.set_custom_in_unit(3.0, 2.0);
        assert!((page.custom_width_mm - 76.2).abs() < 0.01);
        assert!((page.custom_height_mm - 50.8).abs() < 0.01);
    }

    #[test]
    fn unit_conversions_round_trip() {
        assert!((Unit::Inch.to_mm(1.0) - 25.4).abs() < 1e-4);
        assert!((Unit::Px.to_mm(96.0) - 25.4).abs() < 1e-4);
        assert!((Unit::Px.from_mm(25.4) - 96.0).abs() < 1e-3);
        for unit in Unit::ALL {
            let back = unit.to_mm(unit.from_mm(123.4));
            assert!((back - 123.4).abs() < 1e-3, "{unit:?}");
        }
    }

    #[test]
    fn label_uses_the_chosen_unit() {
        let mut page = Page::new(PaperSize::A4, Orientation::Portrait);
        assert_eq!(page.label(), "210 × 297 mm");
        page.unit = Unit::Inch;
        assert_eq!(page.label(), "8.27 × 11.69 in");
        page.unit = Unit::Px;
        assert_eq!(page.label(), "794 × 1123 px");
    }
}
