//! Editor, files, search, terminal and git settings.

use super::definition::{NumberRange, SettingDef, choice_def, list_def, number_def, switch_def, text_def};

/// Same as `theme::CODE_FONT_SIZE`: the size the editor uses until a font size is chosen.
pub const DEFAULT_EDITOR_FONT_SIZE: f64 = 15.;
pub const DEFAULT_TERMINAL_FONT_SIZE: f64 = 12.5;
pub const DEFAULT_LINE_HEIGHT: f64 = 0.;
pub const DEFAULT_TAB_SIZE: f64 = 4.;
pub const DEFAULT_AUTOFETCH_SECONDS: f64 = 180.;

const FONT_SIZE_RANGE: NumberRange = NumberRange { min: 8., max: 40., step: 1. };
const LINE_HEIGHT_RANGE: NumberRange = NumberRange { min: 0., max: 3., step: 0.1 };
const TAB_SIZE_RANGE: NumberRange = NumberRange { min: 1., max: 16., step: 1. };
const AUTOFETCH_RANGE: NumberRange = NumberRange { min: 30., max: 3600., step: 30. };

pub const CURSOR_STYLES: [&str; 3] = ["line", "block", "underline"];
pub const LINE_ENDINGS: [&str; 3] = ["auto", "lf", "crlf"];
pub const ENCODINGS: [&str; 6] = ["utf8", "utf8bom", "utf16le", "utf16be", "windows1252", "iso88591"];
pub const AUTO_SAVE_MODES: [&str; 3] = ["off", "delay", "focus"];
pub const TERMINAL_SHELLS: [&str; 6] = ["", "pwsh", "powershell", "cmd", "gitbash", "wsl"];

fn or_default(text: &str, default: &str) -> String {
    if text.is_empty() { default.to_string() } else { text.to_string() }
}

fn number_or(stored: f64, default: f64) -> f64 {
    if stored > 0. { stored } else { default }
}

pub fn editor_defs() -> Vec<SettingDef> {
    vec![
        number_def("editor.fontSize", FONT_SIZE_RANGE, |p| number_or(p.editor_font_size as f64, DEFAULT_EDITOR_FONT_SIZE), |p, value| p.editor_font_size = value as f32),
        text_def("editor.fontFamily", |p| p.editor_font_family.clone(), |p, value| p.editor_font_family = value),
        number_def("editor.lineHeight", LINE_HEIGHT_RANGE, |p| p.editor_line_height as f64, |p, value| p.editor_line_height = value as f32),
        number_def("editor.tabSize", TAB_SIZE_RANGE, |p| number_or(p.editor_tab_size as f64, DEFAULT_TAB_SIZE), |p, value| p.editor_tab_size = value as usize),
        switch_def("editor.insertSpaces", |p| !p.editor_use_tabs, |p, on| p.editor_use_tabs = !on),
        switch_def("editor.detectIndentation", |p| !p.editor_detect_indentation_off, |p, on| p.editor_detect_indentation_off = !on),
        list_def("editor.rulers", |p| p.editor_rulers.clone(), |p, value| p.editor_rulers = value),
        switch_def("editor.wordWrap", |p| !p.editor_no_wrap, |p, on| p.editor_no_wrap = !on),
        switch_def("editor.renderWhitespace", |p| p.editor_show_whitespace, |p, on| p.editor_show_whitespace = on),
        switch_def("editor.stickyScroll", |p| !p.editor_sticky_scroll_off, |p, on| p.editor_sticky_scroll_off = !on),
        switch_def("editor.errorLens", |p| p.editor_error_lens, |p, on| p.editor_error_lens = on),
        switch_def("editor.minimap", |p| !p.editor_minimap_off, |p, on| p.editor_minimap_off = !on),
        switch_def("editor.inlineBlame", |p| !p.editor_inline_blame_off, |p, on| p.editor_inline_blame_off = !on),
        switch_def("editor.previewTabs", |p| !p.editor_preview_tabs_off, |p, on| p.editor_preview_tabs_off = !on),
        choice_def("editor.cursorStyle", &CURSOR_STYLES, |p| or_default(&p.editor_cursor_style, "line"), |p, value| p.editor_cursor_style = value),
        switch_def("editor.cursorBlinking", |p| !p.editor_cursor_blink_off, |p, on| p.editor_cursor_blink_off = !on),
        switch_def("editor.indentGuides", |p| !p.editor_indent_guides_off, |p, on| p.editor_indent_guides_off = !on),
        switch_def("editor.bracketGuides", |p| !p.editor_bracket_guides_off, |p, on| p.editor_bracket_guides_off = !on),
        switch_def("editor.formatOnSave", |p| !p.format_on_save_off, |p, on| p.format_on_save_off = !on),
        switch_def("editor.formatOnPaste", |p| p.format_on_paste, |p, on| p.format_on_paste = on),
        switch_def("editor.mouseWheelZoom", |p| p.mouse_wheel_zoom, |p, on| p.mouse_wheel_zoom = on),
    ]
}

pub fn files_defs() -> Vec<SettingDef> {
    vec![
        list_def("files.exclude", |p| p.files_exclude.clone(), |p, value| p.files_exclude = value),
        list_def("search.exclude", |p| p.search_exclude.clone(), |p, value| p.search_exclude = value),
        switch_def("files.trimTrailingWhitespace", |p| p.trim_trailing_whitespace, |p, on| p.trim_trailing_whitespace = on),
        switch_def("files.insertFinalNewline", |p| p.insert_final_newline, |p, on| p.insert_final_newline = on),
        choice_def("files.eol", &LINE_ENDINGS, |p| or_default(&p.default_line_ending, "auto"), |p, value| p.default_line_ending = value),
        choice_def("files.encoding", &ENCODINGS, |p| or_default(&p.default_encoding, "utf8"), |p, value| p.default_encoding = value),
        choice_def("files.autoSave", &AUTO_SAVE_MODES, |p| or_default(&p.editor_auto_save, "off"), |p, value| p.editor_auto_save = value),
        switch_def("files.hotExit", |p| !p.hot_exit_off, |p, on| p.hot_exit_off = !on),
        switch_def("files.localHistory", |p| !p.local_history_off, |p, on| p.local_history_off = !on),
        switch_def("files.uploadOnSave", |p| p.upload_on_save, |p, on| p.upload_on_save = on),
        switch_def("files.uploadWithoutAsking", |p| p.upload_without_asking, |p, on| p.upload_without_asking = on),
        switch_def("files.pullOnOpen", |p| !p.pull_on_open_off, |p, on| p.pull_on_open_off = !on),
    ]
}

pub fn terminal_and_git_defs() -> Vec<SettingDef> {
    vec![
        number_def("terminal.fontSize", FONT_SIZE_RANGE, |p| number_or(p.terminal_font_size as f64, DEFAULT_TERMINAL_FONT_SIZE), |p, value| p.terminal_font_size = value as f32),
        text_def("terminal.fontFamily", |p| p.terminal_font_family.clone(), |p, value| p.terminal_font_family = value),
        choice_def("terminal.shell", &TERMINAL_SHELLS, |p| p.terminal_shell.clone(), |p, value| p.terminal_shell = value),
        switch_def("git.autofetch", |p| p.git_autofetch, |p, on| p.git_autofetch = on),
        number_def("git.autofetchPeriod", AUTOFETCH_RANGE, |p| number_or(p.git_autofetch_seconds as f64, DEFAULT_AUTOFETCH_SECONDS), |p, value| p.git_autofetch_seconds = value as u32),
    ]
}
