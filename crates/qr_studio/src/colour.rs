//! Hex colours: parsing, safe output for SVG, and contrast.

pub fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().trim_start_matches('#');
    let expanded: String = match digits.len() {
        3 => digits.chars().flat_map(|character| [character, character]).collect(),
        6 => digits.to_string(),
        _ => return None,
    };
    let value = u32::from_str_radix(&expanded, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

/// "#RRGGBB" for any valid hex, else the fallback. Keeps anything else out of the SVG.
pub fn safe_hex(text: &str, fallback: &str) -> String {
    match parse_hex(text) {
        Some([red, green, blue]) => format!("#{red:02X}{green:02X}{blue:02X}"),
        None => fallback.to_string(),
    }
}

fn channel_luminance(channel: u8) -> f32 {
    let value = channel as f32 / 255.0;
    if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

pub fn luminance(colour: [u8; 3]) -> f32 {
    0.2126 * channel_luminance(colour[0]) + 0.7152 * channel_luminance(colour[1]) + 0.0722 * channel_luminance(colour[2])
}

/// WCAG contrast ratio, 1 to 21.
pub fn contrast_ratio(first: [u8; 3], second: [u8; 3]) -> f32 {
    let (a, b) = (luminance(first), luminance(second));
    let (lighter, darker) = if a > b { (a, b) } else { (b, a) };
    (lighter + 0.05) / (darker + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_short_and_long_hex() {
        assert_eq!(parse_hex("#fff"), Some([255, 255, 255]));
        assert_eq!(parse_hex("1A2b3C"), Some([0x1A, 0x2B, 0x3C]));
        assert_eq!(parse_hex("nope"), None);
        assert_eq!(safe_hex("\"><script>", "#000000"), "#000000");
    }

    #[test]
    fn black_on_white_is_21() {
        assert!((contrast_ratio([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 0.01);
    }
}
