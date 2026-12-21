//! Mirai's theme as the palette webviews get their `--vscode-*` colours from.

use ext_webview::theme::Palette;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use ui::kit::tokens;

pub fn current(cx: &App) -> Palette {
    let theme = cx.theme();
    Palette {
        dark: theme.mode.is_dark(),
        background: tokens::background(cx),
        foreground: tokens::foreground(cx),
        muted_foreground: theme.muted_foreground,
        surface: tokens::surface(cx),
        border: tokens::border(cx),
        accent: tokens::accent(cx),
        accent_foreground: theme.primary_foreground,
        hover: tokens::row_hover(cx),
        selection: tokens::sidebar_selected(cx),
        input_background: tokens::field_fill(cx),
        danger: theme.danger,
        warning: theme.warning,
        success: theme.success,
        link: theme.link,
    }
}

/// The `styles` message for webviews now.
pub fn styles(cx: &App) -> serde_json::Value {
    let palette = current(cx);
    ext_webview::theme::theme_data(&palette, "'Segoe UI', system-ui, sans-serif", "'Cascadia Code', Consolas, 'Courier New', monospace", 13.)
}
