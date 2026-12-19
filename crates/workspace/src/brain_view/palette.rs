//! Colours of the Brain tab: one soft, warm-leaning colour per kind of file so the map reads at a
//! glance in light and dark themes, and one steady colour per agent for the live feed.

use gpui_kit::{Hsla, hsla};

/// The kinds of file the brain knows, as `scan::lang` names them, with their label and hue.
const KINDS: &[(&str, &str, f32)] = &[
    ("rust", "Rust", 22.),
    ("ts", "TypeScript", 42.),
    ("js", "JavaScript", 52.),
    ("php", "PHP", 268.),
    ("python", "Python", 88.),
    ("css", "CSS", 335.),
    ("html", "HTML", 8.),
    ("markdown", "Markdown", 32.),
    ("json", "JSON", 150.),
    ("toml", "TOML", 172.),
    ("yaml", "YAML", 128.),
    ("sql", "SQL", 300.),
    ("shell", "Shell", 105.),
];

pub fn kind_label(lang: &str) -> &'static str {
    KINDS.iter().find(|(name, _, _)| *name == lang).map_or("Other", |(_, label, _)| label)
}

/// The kind's colour at full strength; tiles use it faded.
pub fn kind_color(lang: &str) -> Hsla {
    match KINDS.iter().find(|(name, _, _)| *name == lang) {
        // Markdown is prose: a sand tone with little colour so code stands out next to it.
        Some(("markdown", _, hue)) => hsla(hue / 360., 0.22, 0.56, 1.),
        Some((_, _, hue)) => hsla(hue / 360., 0.48, 0.56, 1.),
        None => hsla(30. / 360., 0.06, 0.58, 1.),
    }
}

/// A steady colour per agent name, from a set that sits well beside the kind colours.
pub fn agent_color(agent: &str) -> Hsla {
    const HUES: [f32; 8] = [16., 40., 140., 280., 190., 330., 90., 220.];
    let hash = agent.bytes().fold(0x811c9dc5u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x01000193));
    hsla(HUES[hash as usize % HUES.len()] / 360., 0.45, 0.52, 1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_label_and_unknown_ones_fall_back() {
        assert_eq!(kind_label("rust"), "Rust");
        assert_eq!(kind_label("nope"), "Other");
        assert_ne!(kind_color("rust"), kind_color("ts"));
        assert_eq!(agent_color("codex-02"), agent_color("codex-02"));
    }
}
