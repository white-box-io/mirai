//! "Will it scan?" rules for a QR layer: too dense, logo too big, colours too close.

use crate::colour::{contrast_ratio, parse_hex};
use crate::document::QrLayer;
use crate::qr_matrix::{encode, level_name};

pub const MAX_MODULES: usize = 57;
pub const MIN_CONTRAST: f32 = 3.0;

#[derive(Clone, PartialEq, Debug)]
pub struct ScanCheck {
    pub ok: bool,
    pub message: String,
}

/// Largest share of the code's area a logo may cover, by error correction level.
pub fn max_logo_area(level: qrcode::EcLevel) -> f32 {
    match level {
        qrcode::EcLevel::L => 0.03,
        qrcode::EcLevel::M => 0.06,
        qrcode::EcLevel::Q => 0.10,
        qrcode::EcLevel::H => 0.15,
    }
}

fn warn(message: impl Into<String>) -> ScanCheck {
    ScanCheck { ok: false, message: message.into() }
}

/// `page_colour` is what shows behind a transparent QR.
pub fn check(layer: &QrLayer, page_colour: &str) -> ScanCheck {
    let data = layer.content.build();
    let matrix = match encode(&data, layer.logo.is_some()) {
        Ok(matrix) => matrix,
        Err(message) => return warn(message),
    };
    if matrix.size > MAX_MODULES {
        return warn(format!("Too dense ({} modules). Use a shorter link.", matrix.size));
    }
    if let Some(logo) = &layer.logo {
        let side = matrix.logo_side_modules(logo.scale) as f32 / matrix.size as f32;
        if side * side > max_logo_area(matrix.level) {
            return warn("Logo covers too much. Make it smaller.");
        }
    }
    let background = layer.background.as_deref().unwrap_or(page_colour);
    if let Some(low) = lowest_contrast(layer, background) {
        if low < MIN_CONTRAST {
            return warn(format!("Low contrast ({low:.1}:1). Use a darker QR or a lighter background."));
        }
    }
    ScanCheck { ok: true, message: format!("Scans correctly · error correction {}", level_name(matrix.level)) }
}

fn lowest_contrast(layer: &QrLayer, background: &str) -> Option<f32> {
    let background = parse_hex(background)?;
    let stops = std::iter::once(layer.colour.as_str()).chain(layer.gradient_to.as_deref());
    stops.filter_map(parse_hex).map(|stop| contrast_ratio(stop, background)).reduce(f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::QrContent;
    use crate::document::{QrLogo, QrStyle};

    fn layer(url: &str) -> QrLayer {
        QrLayer { content: QrContent::Link { url: url.into() }, colour: "#000000".into(), gradient_to: None, background: Some("#FFFFFF".into()), style: QrStyle::Square, logo: None }
    }

    #[test]
    fn normal_link_scans() {
        let result = check(&layer("https://example.com"), "#FFFFFF");
        assert!(result.ok, "{}", result.message);
        assert!(result.message.contains("error correction"));
    }

    #[test]
    fn long_text_is_too_dense() {
        let long = format!("https://example.com/{}", "a".repeat(200));
        let result = check(&layer(&long), "#FFFFFF");
        assert!(!result.ok);
        assert!(result.message.contains("shorter"));
    }

    #[test]
    fn big_logo_is_flagged_and_small_logo_passes() {
        let mut with_logo = layer("https://example.com");
        with_logo.logo = Some(QrLogo { path: String::new(), scale: 0.4 });
        assert!(!check(&with_logo, "#FFFFFF").ok);
        with_logo.logo = Some(QrLogo { path: String::new(), scale: 0.2 });
        assert!(check(&with_logo, "#FFFFFF").ok);
    }

    #[test]
    fn low_contrast_is_flagged() {
        let mut pale = layer("https://example.com");
        pale.colour = "#CCCCCC".into();
        assert!(!check(&pale, "#FFFFFF").ok);
        pale.background = None;
        pale.colour = "#000000".into();
        assert!(!check(&pale, "#111111").ok);
        assert!(check(&pale, "#FFFFFF").ok);
    }

    #[test]
    fn module_threshold_is_57() {
        assert_eq!(MAX_MODULES, 57);
    }
}
