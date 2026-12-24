//! Real brand logos of the providers, one helper for every place a provider is drawn.
//! Codex, Claude, Kaggle and the API key services (NVIDIA, Cloudflare, OpenRouter, DigitalOcean) come from `assets/icons/brand` (Synara's glyph paths, simple-icons for Kaggle); the
//! other logos keep their official colours from `assets/onboarding/providers`. A provider without a logo gets a letter tile.

use gpui_kit::component::theme::Theme;
use gpui_kit::*;
use std::sync::{Arc, Mutex, OnceLock};

const CODEX_SVG: &str = include_str!("../../../assets/icons/brand/openai.svg");
const CLAUDE_SVG: &str = include_str!("../../../assets/icons/brand/claude.svg");
const KAGGLE_SVG: &str = include_str!("../../../assets/icons/brand/kaggle.svg");
const NVIDIA_SVG: &str = include_str!("../../../assets/icons/brand/nvidia.svg");
const CLOUDFLARE_SVG: &str = include_str!("../../../assets/icons/brand/cloudflare.svg");
const OPENROUTER_SVG: &str = include_str!("../../../assets/icons/brand/openrouter.svg");
const DIGITALOCEAN_SVG: &str = include_str!("../../../assets/icons/brand/digitalocean.svg");
const ANTIGRAVITY_SVG: &str = include_str!("../../../assets/onboarding/providers/antigravity.svg");
const OPENCODE_SVG: &str = include_str!("../../../assets/onboarding/providers/opencode.svg");
const QODER_SVG: &str = include_str!("../../../assets/onboarding/providers/qoder.svg");
const KIRO_SVG: &str = include_str!("../../../assets/onboarding/providers/kiro.svg");
const CLINE_SVG: &str = include_str!("../../../assets/onboarding/providers/cline.svg");

const CLAUDE_ORANGE: &str = "#D97757";
const KAGGLE_BLUE: &str = "#20BEFF";

fn logo_key(provider: &str) -> Option<&'static str> {
    match provider {
        "codex" => Some("codex"),
        "claude" => Some("claude"),
        "agy" | "antigravity" => Some("antigravity"),
        "opencode" | "mirai-opencode" => Some("opencode"),
        "qoder" => Some("qoder"),
        "kiro" => Some("kiro"),
        "cline" => Some("cline"),
        "kaggle" => Some("kaggle"),
        "nvidia" => Some("nvidia"),
        "cloudflare" => Some("cloudflare"),
        "openrouter" | "or-free" => Some("openrouter"),
        "digitalocean" | "do" => Some("digitalocean"),
        _ => None,
    }
}

fn logo_markup(key: &str, dark: bool) -> String {
    let foreground = if dark { "#f5f5f5" } else { "#262626" };
    match key {
        "codex" => CODEX_SVG.replace("currentColor", foreground),
        "claude" => CLAUDE_SVG.replace("currentColor", CLAUDE_ORANGE),
        "kaggle" => KAGGLE_SVG.replace("currentColor", KAGGLE_BLUE),
        "nvidia" => NVIDIA_SVG.replace("currentColor", "#76B900"),
        "cloudflare" => CLOUDFLARE_SVG.replace("currentColor", "#F38020"),
        "openrouter" => OPENROUTER_SVG.replace("currentColor", foreground),
        "digitalocean" => DIGITALOCEAN_SVG.replace("currentColor", "#0080FF"),
        "antigravity" => ANTIGRAVITY_SVG.to_string(),
        "opencode" if dark => OPENCODE_SVG.replace("#211E1E", "#F1ECEC").replace("#BCBBBB", "#6B6767"),
        "opencode" => OPENCODE_SVG.to_string(),
        "qoder" => QODER_SVG.to_string(),
        "kiro" => KIRO_SVG.to_string(),
        _ => CLINE_SVG.replace("#1C1C24", foreground),
    }
}

fn logo_image(key: &'static str, dark: bool) -> Arc<Image> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<(&'static str, bool), Arc<Image>>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.entry((key, dark)).or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, logo_markup(key, dark).into_bytes()))).clone()
}

/// The provider's real logo at `size`, else a tile with its first letter.
pub fn brand_icon(provider: &str, size: Pixels, theme: &Theme) -> AnyElement {
    match logo_key(provider) {
        Some(key) => img(logo_image(key, theme.mode.is_dark())).size(size).flex_none().into_any_element(),
        None => {
            let letter = provider.chars().next().map(|first| first.to_uppercase().to_string()).unwrap_or_default();
            div()
                .size(size)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(crate::kit::tokens::radius_md())
                .bg(theme.muted_foreground.opacity(0.2))
                .text_color(theme.foreground)
                .text_size(size * 0.62)
                .font_weight(FontWeight::SEMIBOLD)
                .child(letter)
                .into_any_element()
        }
    }
}
