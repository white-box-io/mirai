//! The pictures the tour draws: the ASCII landscape and one glyph per agent.
//! Each is decoded the first time it is drawn, and dropped with the tour, so a Mirai
//! that already finished the tour never holds them.

use gpui_kit::*;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

const BACKDROP_LIGHT: &[u8] = include_bytes!("../../../../assets/onboarding/hero-ascii-light.png");
const BACKDROP_DARK: &[u8] = include_bytes!("../../../../assets/onboarding/hero-ascii-dark.png");

const CODEX: &str = include_str!("../../../../assets/onboarding/providers/codex.svg");
const CLAUDE: &str = include_str!("../../../../assets/onboarding/providers/claude.svg");
const ANTIGRAVITY: &str = include_str!("../../../../assets/onboarding/providers/antigravity.svg");
const OPENCODE: &str = include_str!("../../../../assets/onboarding/providers/opencode.svg");
const QODER: &str = include_str!("../../../../assets/onboarding/providers/qoder.svg");
const KIRO: &str = include_str!("../../../../assets/onboarding/providers/kiro.svg");
const CLINE: &str = include_str!("../../../../assets/onboarding/providers/cline.svg");

/// Synara's foreground in each theme, for the one-colour glyphs.
const FOREGROUND_LIGHT: &str = "#262626";
const FOREGROUND_DARK: &str = "#f5f5f5";

#[derive(Default)]
pub(super) struct Artwork {
    backdrop_light: OnceCell<Arc<Image>>,
    backdrop_dark: OnceCell<Arc<Image>>,
    glyphs: RefCell<HashMap<(&'static str, bool), Arc<Image>>>,
}

fn png(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

fn glyph_markup(key: &str, dark: bool) -> String {
    let foreground = if dark { FOREGROUND_DARK } else { FOREGROUND_LIGHT };
    match key {
        "codex" => CODEX.replace("currentColor", foreground),
        "claude" => CLAUDE.to_string(),
        "antigravity" => ANTIGRAVITY.to_string(),
        "opencode" if dark => OPENCODE.replace("#211E1E", "#F1ECEC").replace("#BCBBBB", "#6B6767"),
        "opencode" => OPENCODE.to_string(),
        "qoder" => QODER.to_string(),
        "kiro" => KIRO.to_string(),
        _ if dark => CLINE.replace("#1C1C24", "#f5f5f5"),
        _ => CLINE.to_string(),
    }
}

impl Artwork {
    pub(super) fn backdrop(&self, dark: bool) -> Arc<Image> {
        let cell = if dark { &self.backdrop_dark } else { &self.backdrop_light };
        cell.get_or_init(|| png(if dark { BACKDROP_DARK } else { BACKDROP_LIGHT })).clone()
    }

    pub(super) fn glyph(&self, key: &'static str, dark: bool) -> Arc<Image> {
        let mut glyphs = self.glyphs.borrow_mut();
        glyphs.entry((key, dark)).or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, glyph_markup(key, dark).into_bytes()))).clone()
    }
}
