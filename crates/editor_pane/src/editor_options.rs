//! Editor settings the window hands to the pane (Settings → Editor): looks, indentation and what a save does.

use super::*;

static FONT_SIZE_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Smallest and largest font size Ctrl + mouse wheel and the settings reach.
const MIN_FONT_SIZE: f32 = 8.;
const MAX_FONT_SIZE: f32 = 40.;

#[derive(Clone, Debug, PartialEq)]
pub struct EditorOptions {
    /// Font size in px; 0 = the built-in size.
    pub font_size: f32,
    /// Empty = the built-in code font.
    pub font_family: String,
    /// Multiple of the font size; 0 = the built-in one.
    pub line_height: f32,
    pub use_tabs: bool,
    pub indent_guides: bool,
    pub bracket_guides: bool,
    pub trim_trailing_whitespace: bool,
    pub insert_final_newline: bool,
    pub format_on_paste: bool,
    pub mouse_wheel_zoom: bool,
    /// A file indented another way than the tab size setting keeps its own way.
    pub detect_indentation: bool,
    /// Columns where a thin vertical line is drawn.
    pub rulers: Vec<usize>,
}

impl Default for EditorOptions {
    fn default() -> Self {
        Self {
            font_size: 0.,
            font_family: String::new(),
            line_height: 0.,
            use_tabs: false,
            indent_guides: true,
            bracket_guides: true,
            trim_trailing_whitespace: false,
            insert_final_newline: false,
            format_on_paste: false,
            mouse_wheel_zoom: false,
            detect_indentation: true,
            rulers: Vec::new(),
        }
    }
}

impl EditorOptions {
    pub fn effective_font_size(&self) -> f32 {
        if self.font_size > 0. { self.font_size } else { theme::CODE_FONT_SIZE }
    }

    pub fn effective_line_height(&self) -> Pixels {
        let ratio = if self.line_height > 0. { self.line_height } else { theme::CODE_LINE_HEIGHT };
        px((self.effective_font_size() * ratio).round())
    }

    pub fn effective_font_family(&self) -> SharedString {
        if self.font_family.trim().is_empty() { theme::CODE_FONT.into() } else { self.font_family.trim().to_string().into() }
    }

    /// The size one wheel notch away (`direction` 1 = bigger), kept in range.
    pub fn zoomed_font_size(&self, direction: i32) -> f32 {
        (self.effective_font_size() + direction as f32).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
    }
}

impl EditorPane {
    pub fn options(&self) -> &EditorOptions {
        &self.options
    }

    /// Takes new options: the tab character applies to open files at once, the rest on the next frame or save.
    pub fn set_options(&mut self, options: EditorOptions, cx: &mut Context<Self>) {
        let tab_changed = options.use_tabs != self.options.use_tabs || options.detect_indentation != self.options.detect_indentation;
        self.options = options;
        if tab_changed {
            self.apply_tab_size(cx);
        }
        cx.notify();
    }

    pub(super) fn tab_size_setting(&self) -> TabSize {
        TabSize { tab_size: self.tab_size, hard_tabs: self.options.use_tabs }
    }

    /// The tab a file uses: its own detected indentation when detection is on, else the setting.
    pub(super) fn tab_for(&self, indent: Option<(usize, bool)>) -> TabSize {
        match indent.filter(|_| self.options.detect_indentation) {
            Some((_, true)) => TabSize { tab_size: self.tab_size, hard_tabs: true },
            Some((size, false)) => TabSize { tab_size: size, hard_tabs: false },
            None => self.tab_size_setting(),
        }
    }

    pub(super) fn apply_tab_size(&mut self, cx: &mut Context<Self>) {
        for file in &self.files {
            let tab = self.tab_for(file.indent);
            file.editor.update(cx, |editor, cx| editor.set_tab_size(tab, cx));
        }
    }

    /// Ctrl + mouse wheel: one step bigger or smaller, when the zoom setting is on.
    pub(super) fn zoom_with_wheel(&mut self, wheel_delta_y: f32, cx: &mut Context<Self>) {
        if !self.options.mouse_wheel_zoom || wheel_delta_y == 0. {
            return;
        }
        let size = self.options.zoomed_font_size(if wheel_delta_y > 0. { 1 } else { -1 });
        self.options.font_size = size;
        self.requested_font_size = Some(size);
        FONT_SIZE_REQUESTED.store(true, std::sync::atomic::Ordering::Release);
        cx.notify();
    }

    /// The font size a wheel zoom asked for since the last call; the window saves it as the setting.
    pub fn take_requested_font_size(&mut self) -> Option<f32> {
        FONT_SIZE_REQUESTED.store(false, std::sync::atomic::Ordering::Release);
        self.requested_font_size.take()
    }

    /// True while a wheel zoom chose a font size the window has not saved yet.
    pub fn has_requested_font_size(&self) -> bool {
        FONT_SIZE_REQUESTED.load(std::sync::atomic::Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn defaults_follow_the_built_in_font() {
        let options = EditorOptions::default();
        assert_eq!(options.effective_font_size(), theme::CODE_FONT_SIZE);
        assert_eq!(options.effective_font_family().as_ref(), theme::CODE_FONT);
    }

    #[::core::prelude::v1::test]
    fn wheel_zoom_steps_by_one_and_stays_in_range() {
        let mut options = EditorOptions { font_size: 15., ..Default::default() };
        assert_eq!(options.zoomed_font_size(1), 16.);
        assert_eq!(options.zoomed_font_size(-1), 14.);
        options.font_size = MAX_FONT_SIZE;
        assert_eq!(options.zoomed_font_size(1), MAX_FONT_SIZE);
        options.font_size = MIN_FONT_SIZE;
        assert_eq!(options.zoomed_font_size(-1), MIN_FONT_SIZE);
    }
}
