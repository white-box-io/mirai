//! Disable JavaScript / CSS for one tab. JavaScript uses the WebView2 setting (then reloads);
//! CSS switches every style sheet of the page off and on again.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Mutex;

use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use super::close_footer;
use crate::MiraiWindow;
use crate::browser_engine::BrowserEngine;

/// Tabs whose style sheets this tool switched off (a navigation brings them back, so the switch is only a hint).
static CSS_OFF_TABS: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

pub(super) fn css_script(disabled: bool) -> String {
    format!("(function () {{ for (const sheet of document.styleSheets) {{ try {{ sheet.disabled = {disabled}; }} catch (error) {{}} }} }})();")
}

fn set_css_off(id: u32, off: bool) {
    let mut tabs = CSS_OFF_TABS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let tabs = tabs.get_or_insert_with(HashSet::new);
    if off { tabs.insert(id) } else { tabs.remove(&id) };
}

fn css_is_off(id: u32) -> bool {
    CSS_OFF_TABS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().is_some_and(|tabs| tabs.contains(&id))
}

pub(super) fn forget(id: u32) {
    if let Some(tabs) = CSS_OFF_TABS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
        tabs.remove(&id);
    }
}

struct ScriptSwitches {
    id: u32,
    engine: Rc<BrowserEngine>,
    javascript_off: bool,
    css_off: bool,
}

impl ScriptSwitches {
    fn toggle_javascript(&mut self, cx: &mut Context<Self>) {
        self.javascript_off = !self.javascript_off;
        if self.engine.set_script_enabled(!self.javascript_off) {
            self.engine.reload();
        }
        cx.notify();
    }

    fn toggle_css(&mut self, cx: &mut Context<Self>) {
        self.css_off = !self.css_off;
        set_css_off(self.id, self.css_off);
        self.engine.run_script(&css_script(self.css_off));
        cx.notify();
    }

    fn switch_row(&self, label: &'static str, hint: &'static str, switch: Switch, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        h_flex()
            .justify_between()
            .items_center()
            .gap_3()
            .child(v_flex().child(div().text_sm().child(label)).child(div().text_xs().text_color(theme.muted_foreground).child(hint)))
            .child(switch)
    }
}

impl Render for ScriptSwitches {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let javascript = Switch::new("tool-switch-javascript").checked(self.javascript_off).on_click(cx.listener(|this, _, _, cx| this.toggle_javascript(cx)));
        let css = Switch::new("tool-switch-css").checked(self.css_off).on_click(cx.listener(|this, _, _, cx| this.toggle_css(cx)));
        v_flex()
            .gap_4()
            .child(self.switch_row("Disable JavaScript", "Reloads the tab with scripts off", javascript, cx))
            .child(self.switch_row("Disable CSS", "Turns every style sheet off, the page shows plain", css, cx))
    }
}

impl MiraiWindow {
    pub(crate) fn browser_tool_disable_scripts(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        let javascript_off = !engine.script_enabled();
        let css_off = css_is_off(id);
        let switches = cx.new(|_| ScriptSwitches { id, engine, javascript_off, css_off });
        window.open_dialog(cx, move |dialog, _, _| dialog.title("Disable JavaScript / CSS").w(px(440.)).child(switches.clone()).footer(close_footer()));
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
}
