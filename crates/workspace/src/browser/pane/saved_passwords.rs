//! The More menu switch "Save passwords": WebView2 offers to save and fill passwords in the person's tabs.

use super::*;

impl MiraiWindow {
    pub(crate) fn browser_toggle_save_passwords(&mut self, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.browser_save_passwords_off = !preferences.browser_save_passwords_off;
        agent::store::save_preferences(&preferences);
        let on = !preferences.browser_save_passwords_off;
        for browser in self.browsers.values().filter(|browser| !browser.agent_profile) {
            if let Some(engine) = &browser.engine {
                engine.set_password_save(on);
            }
        }
        cx.notify();
    }
}
