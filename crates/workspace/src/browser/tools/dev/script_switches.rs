//! Turn JavaScript or CSS off for one tab, straight from the Tools menu (a check mark shows when off).
//! JavaScript uses the WebView2 setting (then reloads); CSS switches every style sheet of the page off and on again.

use std::collections::HashSet;
use std::sync::Mutex;

use gpui_kit::*;

use crate::MiraiWindow;

/// Tabs whose style sheets this tool switched off (a navigation brings them back, so the mark is only a hint).
static CSS_OFF_TABS: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

pub(super) fn css_script(disabled: bool) -> String {
    format!("(function () {{ for (const sheet of document.styleSheets) {{ try {{ sheet.disabled = {disabled}; }} catch (error) {{}} }} }})();")
}

fn set_css_off(id: u32, off: bool) {
    let mut tabs = CSS_OFF_TABS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let tabs = tabs.get_or_insert_with(HashSet::new);
    if off { tabs.insert(id) } else { tabs.remove(&id) };
}

pub(crate) fn css_is_off(id: u32) -> bool {
    CSS_OFF_TABS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().is_some_and(|tabs| tabs.contains(&id))
}

pub(super) fn forget(id: u32) {
    if let Some(tabs) = CSS_OFF_TABS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
        tabs.remove(&id);
    }
}

impl MiraiWindow {
    /// Whether this tab runs with JavaScript turned off.
    pub(crate) fn browser_javascript_off(&self, id: u32) -> bool {
        self.tool_engine(id).is_some_and(|engine| !engine.script_enabled())
    }

    pub(crate) fn browser_tool_toggle_javascript(&mut self, id: u32, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        if engine.set_script_enabled(!engine.script_enabled()) {
            engine.reload();
        }
        cx.notify();
    }

    pub(crate) fn browser_tool_toggle_css(&mut self, id: u32, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        let off = !css_is_off(id);
        set_css_off(id, off);
        engine.run_script(&css_script(off));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn css_script_sets_the_disabled_flag_on_every_sheet() {
        assert!(css_script(true).contains("sheet.disabled = true"));
        assert!(css_script(false).contains("sheet.disabled = false"));
    }

    #[::core::prelude::v1::test]
    fn css_mark_follows_the_toggle() {
        set_css_off(9_001, true);
        assert!(css_is_off(9_001));
        forget(9_001);
        assert!(!css_is_off(9_001));
    }
}
