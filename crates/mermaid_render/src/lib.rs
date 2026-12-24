//! Mermaid diagram source to SVG, drawn in-process by `mermaid-rs-renderer` (no browser), and cached on disk
//! by a hash of the source and the theme, so a diagram is drawn once.

use std::path::PathBuf;

use mermaid_rs_renderer::{RenderOptions, Theme};

/// Grays only, on a transparent background, so the diagram sits on Mirai's light or dark surface.
fn theme(dark: bool) -> Theme {
    let mut theme = if dark { Theme::dark() } else { Theme::neutral() };
    let (fill, border, text, line, label, cluster) = if dark {
        ("#2b2b2b", "#4a4a4a", "#e4e4e4", "#9b9b9b", "#1f1f1f", "#242424")
    } else {
        ("#f1f1f1", "#cfcfcf", "#1f1f1f", "#6b6b6b", "#ffffff", "#fafafa")
    };
    theme.font_family = "'Segoe UI', system-ui, sans-serif".to_string();
    theme.background = "transparent".to_string();
    theme.primary_color = fill.to_string();
    theme.primary_border_color = border.to_string();
    theme.primary_text_color = text.to_string();
    theme.text_color = text.to_string();
    theme.line_color = line.to_string();
    theme.edge_label_background = label.to_string();
    theme.cluster_background = cluster.to_string();
    theme.cluster_border = border.to_string();
    theme.sequence_actor_fill = fill.to_string();
    theme.sequence_actor_border = border.to_string();
    theme.sequence_actor_line = border.to_string();
    theme.sequence_note_fill = cluster.to_string();
    theme.sequence_note_border = border.to_string();
    theme.sequence_activation_fill = fill.to_string();
    theme.sequence_activation_border = border.to_string();
    theme
}

/// True for a fenced code block's language that holds a diagram.
pub fn is_mermaid(language: &str) -> bool {
    language.trim().eq_ignore_ascii_case("mermaid")
}

/// The diagram as SVG text, or the renderer's error in one line.
pub fn render_svg(source: &str, dark: bool) -> Result<String, String> {
    let options = RenderOptions { theme: theme(dark), ..RenderOptions::default() };
    mermaid_rs_renderer::render_with_options(source.trim(), options).map_err(|error| error.to_string().lines().next().unwrap_or("could not draw the diagram").to_string())
}

/// FNV-1a 64: stable across Rust versions, unlike std's hasher.
fn fnv1a(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// A stable name for the cached SVG of this source and theme (a new crate version draws again).
pub fn cache_key(source: &str, dark: bool) -> String {
    let theme = if dark { "dark" } else { "light" };
    let text = format!("{}\u{0}{theme}\u{0}{}", source.trim(), env!("CARGO_PKG_VERSION"));
    format!("{:016x}", fnv1a(text.bytes()))
}

#[cfg(not(test))]
pub fn cache_dir() -> PathBuf {
    paths::mirai_dir().join("cache").join("mermaid")
}

#[cfg(test)]
pub fn cache_dir() -> PathBuf {
    std::env::temp_dir().join(format!("mirai-mermaid-test-{}", std::process::id()))
}

fn cache_file(source: &str, dark: bool) -> PathBuf {
    cache_dir().join(format!("{}.svg", cache_key(source, dark)))
}

/// The cached SVG file, if this diagram was drawn before.
pub fn cached_svg(source: &str, dark: bool) -> Option<PathBuf> {
    Some(cache_file(source, dark)).filter(|path| path.is_file())
}

/// The cached SVG file, drawing and saving it first when missing. Errors are not cached.
pub fn render_cached(source: &str, dark: bool) -> Result<PathBuf, String> {
    if let Some(path) = cached_svg(source, dark) {
        return Ok(path);
    }
    let svg = render_svg(source, dark)?;
    let path = cache_file(source, dark);
    std::fs::create_dir_all(cache_dir()).map_err(|error| error.to_string())?;
    paths::safe_file::atomic_write(&path, svg.as_bytes()).map_err(|error| error.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLES: [(&str, &str); 6] = [
        ("flowchart", "flowchart TD\n  A[Start] --> B{Ok?}\n  B -->|yes| C[Ship]\n  B -->|no| D[Fix]"),
        ("sequence", "sequenceDiagram\n  Alice->>Bob: Hello\n  Bob-->>Alice: Hi"),
        ("class", "classDiagram\n  Animal <|-- Duck\n  Animal : +int age\n  Duck : +swim()"),
        ("state", "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Busy\n  Busy --> [*]"),
        ("er", "erDiagram\n  CUSTOMER ||--o{ ORDER : places"),
        ("gantt", "gantt\n  title Plan\n  dateFormat YYYY-MM-DD\n  section A\n  Task one :a1, 2026-01-01, 3d"),
    ];

    #[test]
    fn cache_key_is_stable_and_follows_the_theme() {
        assert_eq!(cache_key("graph TD; A-->B", false), cache_key("  graph TD; A-->B \n", false));
        assert_ne!(cache_key("graph TD; A-->B", false), cache_key("graph TD; A-->B", true));
        assert!(is_mermaid(" Mermaid "));
        assert!(!is_mermaid("rust"));
    }

    #[test]
    fn draws_the_common_diagram_kinds() {
        for (name, source) in SAMPLES {
            for dark in [false, true] {
                let started = std::time::Instant::now();
                let svg = render_svg(source, dark).unwrap_or_else(|error| panic!("{name}: {error}"));
                assert!(svg.contains("<svg"), "{name} gave no svg");
                eprintln!("{name} dark={dark}: {:?}", started.elapsed());
            }
        }
    }

    #[test]
    fn caches_once_and_reuses_the_file() {
        let source = "flowchart LR; cached-->once";
        let first = render_cached(source, false).unwrap();
        let written = std::fs::metadata(&first).unwrap().modified().unwrap();
        let second = render_cached(source, false).unwrap();
        assert_eq!(first, second);
        assert_eq!(std::fs::metadata(&second).unwrap().modified().unwrap(), written);
        let _ = std::fs::remove_dir_all(cache_dir());
    }
}
