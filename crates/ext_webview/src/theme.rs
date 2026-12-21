//! themeing.ts `getWebviewThemeData`: the `styles` message that gives a webview the `--vscode-*` CSS variables.
//! Mirai's theme is mapped onto the VS Code colour ids extensions' pages use most.

use gpui_kit::{Hsla, Rgba};
use serde_json::{Map, Value, json};

/// The few colours of Mirai's theme every VS Code colour id is built from.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub background: Hsla,
    pub foreground: Hsla,
    pub muted_foreground: Hsla,
    /// Side bar and panel surfaces.
    pub surface: Hsla,
    pub border: Hsla,
    pub accent: Hsla,
    pub accent_foreground: Hsla,
    pub hover: Hsla,
    pub selection: Hsla,
    pub input_background: Hsla,
    pub danger: Hsla,
    pub warning: Hsla,
    pub success: Hsla,
    pub link: Hsla,
}

/// color.ts `Color.Format.CSS.format`: `#rrggbb` when opaque, else `rgba(…)`.
pub fn css_color(color: Hsla) -> String {
    let color = Rgba::from(color);
    let byte = |value: f32| (value * 255.).round().clamp(0., 255.) as u8;
    let (r, g, b) = (byte(color.r), byte(color.g), byte(color.b));
    if color.a >= 1. {
        return format!("#{r:02x}{g:02x}{b:02x}");
    }
    format!("rgba({r}, {g}, {b}, {:.2})", color.a)
}

fn faded(color: Hsla, alpha: f32) -> Hsla {
    Hsla { a: color.a * alpha, ..color }
}

/// VS Code colour ids and their colour for `palette`.
pub fn color_ids(p: &Palette) -> Vec<(&'static str, Hsla)> {
    vec![
        ("foreground", p.foreground),
        ("descriptionForeground", p.muted_foreground),
        ("disabledForeground", faded(p.muted_foreground, 0.6)),
        ("errorForeground", p.danger),
        ("icon.foreground", p.foreground),
        ("focusBorder", p.accent),
        ("widget.border", p.border),
        ("widget.shadow", faded(Hsla::black(), if p.dark { 0.36 } else { 0.16 })),
        ("selection.background", p.selection),
        ("sash.hoverBorder", p.accent),
        ("editor.background", p.background),
        ("editor.foreground", p.foreground),
        ("editor.selectionBackground", p.selection),
        ("editor.inactiveSelectionBackground", faded(p.selection, 0.6)),
        ("editor.findMatchHighlightBackground", faded(p.warning, 0.3)),
        ("editorWidget.background", p.surface),
        ("editorWidget.foreground", p.foreground),
        ("editorWidget.border", p.border),
        ("editorHoverWidget.background", p.surface),
        ("editorHoverWidget.border", p.border),
        ("editorGroupHeader.tabsBackground", p.surface),
        ("editorError.foreground", p.danger),
        ("editorWarning.foreground", p.warning),
        ("editorInfo.foreground", p.accent),
        ("editorLineNumber.foreground", p.muted_foreground),
        ("sideBar.background", p.surface),
        ("sideBar.foreground", p.foreground),
        ("sideBar.border", p.border),
        ("sideBarTitle.foreground", p.foreground),
        ("sideBarSectionHeader.background", p.surface),
        ("sideBarSectionHeader.foreground", p.foreground),
        ("sideBarSectionHeader.border", p.border),
        ("panel.background", p.surface),
        ("panel.border", p.border),
        ("panelTitle.activeForeground", p.foreground),
        ("panelTitle.inactiveForeground", p.muted_foreground),
        ("activityBar.background", p.surface),
        ("titleBar.activeBackground", p.surface),
        ("statusBar.background", p.surface),
        ("statusBar.foreground", p.foreground),
        ("button.background", p.accent),
        ("button.foreground", p.accent_foreground),
        ("button.hoverBackground", faded(p.accent, 0.88)),
        ("button.border", Hsla::transparent_black()),
        ("button.secondaryBackground", p.hover),
        ("button.secondaryForeground", p.foreground),
        ("button.secondaryHoverBackground", p.selection),
        ("input.background", p.input_background),
        ("input.foreground", p.foreground),
        ("input.border", p.border),
        ("input.placeholderForeground", p.muted_foreground),
        ("inputOption.activeBackground", faded(p.accent, 0.25)),
        ("inputOption.activeBorder", p.accent),
        ("inputValidation.errorBackground", faded(p.danger, 0.15)),
        ("inputValidation.errorBorder", p.danger),
        ("dropdown.background", p.input_background),
        ("dropdown.foreground", p.foreground),
        ("dropdown.border", p.border),
        ("dropdown.listBackground", p.surface),
        ("checkbox.background", p.input_background),
        ("checkbox.foreground", p.foreground),
        ("checkbox.border", p.border),
        ("list.hoverBackground", p.hover),
        ("list.hoverForeground", p.foreground),
        ("list.activeSelectionBackground", p.selection),
        ("list.activeSelectionForeground", p.foreground),
        ("list.inactiveSelectionBackground", p.hover),
        ("list.focusOutline", p.accent),
        ("list.highlightForeground", p.accent),
        ("list.errorForeground", p.danger),
        ("list.warningForeground", p.warning),
        ("quickInput.background", p.surface),
        ("quickInput.foreground", p.foreground),
        ("menu.background", p.surface),
        ("menu.foreground", p.foreground),
        ("menu.selectionBackground", p.selection),
        ("menu.border", p.border),
        ("toolbar.hoverBackground", p.hover),
        ("textLink.foreground", p.link),
        ("textLink.activeForeground", p.link),
        ("textCodeBlock.background", p.surface),
        ("textPreformat.foreground", p.foreground),
        ("textPreformat.background", p.hover),
        ("textBlockQuote.background", p.surface),
        ("textBlockQuote.border", p.border),
        ("textSeparator.foreground", p.border),
        ("badge.background", p.accent),
        ("badge.foreground", p.accent_foreground),
        ("progressBar.background", p.accent),
        ("scrollbar.shadow", faded(Hsla::black(), 0.2)),
        ("scrollbarSlider.background", faded(p.muted_foreground, 0.25)),
        ("scrollbarSlider.hoverBackground", faded(p.muted_foreground, 0.4)),
        ("scrollbarSlider.activeBackground", faded(p.muted_foreground, 0.55)),
        ("notifications.background", p.surface),
        ("notifications.foreground", p.foreground),
        ("terminal.background", p.background),
        ("terminal.foreground", p.foreground),
        ("charts.red", p.danger),
        ("charts.yellow", p.warning),
        ("charts.green", p.success),
        ("charts.blue", p.accent),
        ("chat.requestBackground", p.surface),
        ("chat.requestBorder", p.border),
        ("gitDecoration.addedResourceForeground", p.success),
        ("gitDecoration.modifiedResourceForeground", p.warning),
        ("gitDecoration.deletedResourceForeground", p.danger),
        ("diffEditor.insertedTextBackground", faded(p.success, 0.18)),
        ("diffEditor.removedTextBackground", faded(p.danger, 0.18)),
        ("testing.iconPassed", p.success),
        ("testing.iconFailed", p.danger),
    ]
}

/// The `styles` message: CSS variables, the theme kind and fonts.
pub fn theme_data(palette: &Palette, ui_font: &str, editor_font: &str, editor_font_size: f32) -> Value {
    let mut styles = Map::new();
    styles.insert("vscode-font-family".into(), json!(ui_font));
    styles.insert("vscode-font-weight".into(), json!("normal"));
    styles.insert("vscode-font-size".into(), json!("13px"));
    styles.insert("vscode-editor-font-family".into(), json!(editor_font));
    styles.insert("vscode-editor-font-weight".into(), json!("normal"));
    styles.insert("vscode-editor-font-size".into(), json!(format!("{editor_font_size}px")));
    styles.insert("text-link-decoration".into(), json!("none"));
    for (id, color) in color_ids(palette) {
        styles.insert(format!("vscode-{}", id.replace('.', "-")), json!(css_color(color)));
    }
    let active_theme = if palette.dark { "vscode-dark" } else { "vscode-light" };
    json!({ "styles": styles, "activeTheme": active_theme, "themeId": active_theme, "themeLabel": "Mirai", "reduceMotion": false, "screenReader": false })
}
