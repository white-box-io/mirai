//! "~1.2k tokens" next to the context ring: an estimate for the draft plus the files it mentions.
//! Files are counted from their size (no reading), so it is cheap enough to run on every repaint.

use gpui_kit::component::theme::Theme;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

pub const LARGE_MESSAGE_TOKENS: usize = 20_000;
const BYTES_PER_TOKEN: u64 = 4;

pub fn draft_tokens(draft: &str, folder: &str) -> usize {
    context::estimate(draft) + attached_file_tokens(draft, folder)
}

fn attached_file_tokens(draft: &str, folder: &str) -> usize {
    if folder.is_empty() {
        return 0;
    }
    agent::attachments::mentioned_paths(draft)
        .iter()
        .filter_map(|mentioned| agent::attachments::resolve(mentioned, folder))
        .filter_map(|path| text_file_size(&path))
        .map(|bytes| (bytes / BYTES_PER_TOKEN) as usize)
        .sum()
}

fn text_file_size(path: &std::path::Path) -> Option<u64> {
    let is_image = path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| matches!(extension.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp"));
    let metadata = std::fs::metadata(path).ok().filter(|metadata| metadata.is_file())?;
    (!is_image).then(|| metadata.len())
}

pub fn format_tokens(tokens: usize, compact: bool) -> String {
    let amount = if tokens < 1000 { format!("~{tokens}") } else { format!("~{:.1}k", tokens as f64 / 1000.) };
    if compact { amount } else { format!("{amount} tokens") }
}

pub fn is_large(tokens: usize) -> bool {
    tokens > LARGE_MESSAGE_TOKENS
}

/// `None` for an empty draft: nothing to show.
pub fn counter(tokens: usize, compact: bool, theme: &Theme) -> Option<Stateful<Div>> {
    if tokens == 0 {
        return None;
    }
    let large = is_large(tokens);
    let label = div()
        .id("composer-token-count")
        .flex_none()
        .text_xs()
        .text_color(if large { theme.warning } else { theme.muted_foreground })
        .child(format_tokens(tokens, compact));
    Some(if large { label.tooltip(|window, cx| Tooltip::new("Large message").build(window, cx)) } else { label })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn small_counts_are_plain() {
        assert_eq!(format_tokens(850, false), "~850 tokens");
        assert_eq!(format_tokens(0, true), "~0");
    }

    #[::core::prelude::v1::test]
    fn thousands_get_one_decimal() {
        assert_eq!(format_tokens(1234, false), "~1.2k tokens");
        assert_eq!(format_tokens(20_500, true), "~20.5k");
    }

    #[::core::prelude::v1::test]
    fn warning_starts_above_twenty_thousand() {
        assert!(!is_large(20_000));
        assert!(is_large(20_001));
    }

    #[::core::prelude::v1::test]
    fn mentioned_text_file_counts_by_size() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.txt"), "x".repeat(4000)).unwrap();
        std::fs::write(folder.path().join("b.png"), vec![0u8; 4000]).unwrap();
        let folder_text = folder.path().to_string_lossy().to_string();
        assert_eq!(attached_file_tokens("see @a.txt and @b.png and @missing.rs", &folder_text), 1000);
    }
}
