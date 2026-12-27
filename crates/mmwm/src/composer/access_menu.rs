//! What the agent may do without asking: the same four levels for every agent, and the commands always allowed in
//! this project. Keys 1 to 4 pick while the menu is open.

use agent::access::AccessLevel;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;
use ui::kit::composer::{mode_chip_content, pill};
use ui::kit::menu::popover_surface;
use ui::kit::tokens;

use crate::MmwmWindow;
use crate::kit::{Sound, ghost_button, icon_button, play};
use crate::look;
use crate::window::regions::Region;

const MENU_WIDTH: Pixels = px(344.);
const LEVELS: [AccessLevel; 4] = [AccessLevel::ReadOnly, AccessLevel::Ask, AccessLevel::Edit, AccessLevel::Full];

pub(crate) struct AccessMenu {
    pub open: bool,
    /// The level a new thread starts on: the last one picked in either window.
    pub home_level: AccessLevel,
    /// The project's always allowed commands, read when the menu opens.
    allowed: Vec<String>,
    adding: bool,
    input: Entity<InputState>,
    _subscription: Subscription,
}

impl AccessMenu {
    pub fn new(window: &mut Window, cx: &mut Context<MmwmWindow>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("cargo test"));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.allow_typed_command(window, cx);
            }
        });
        Self { open: false, home_level: agent::store::load_preferences().default_access, allowed: Vec::new(), adding: false, input, _subscription: subscription }
    }
}

/// 0 for "1" up to 3 for "4".
fn level_for_key(key: &str) -> Option<AccessLevel> {
    LEVELS.get(key.parse::<usize>().ok()?.checked_sub(1)?).copied()
}

impl MmwmWindow {
    fn shown_access(&self) -> AccessLevel {
        self.shown.composer.access.unwrap_or(self.access_menu.home_level)
    }

    pub(super) fn render_access_chip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let content = mode_chip_content(self.shown_access().label().to_string(), self.composer_row_width.is_compact(), &theme);
        pill("mmwm-access", false, &theme).child(content).tooltip("What the agent may do without asking").on_click(cx.listener(|this, _, window, cx| this.toggle_access_menu(window, cx)))
    }

    fn toggle_access_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.access_menu.open = !self.access_menu.open;
        self.access_menu.adding = false;
        play(if self.access_menu.open { Sound::MenuOpen } else { Sound::PanelClose });
        if self.access_menu.open {
            self.access_menu.home_level = agent::store::load_preferences().default_access;
            self.read_allowed_commands(cx);
        }
        self.focus_composer(window, cx);
        self.redraw(Region::Frame, cx);
    }

    fn read_allowed_commands(&mut self, cx: &mut Context<Self>) {
        let folder = self.current_folder();
        cx.spawn(async move |this, cx| {
            let link = cx.background_executor().spawn(async move { office::connection::link_holding(&folder) }).await;
            let _ = this.update(cx, |this, cx| {
                this.access_menu.allowed = link.map(|link| link.allowed_commands).unwrap_or_default();
                this.redraw(Region::Frame, cx);
            });
        })
        .detach();
    }

    fn pick_access(&mut self, level: AccessLevel, cx: &mut Context<Self>) {
        play(Sound::Toggle);
        self.access_menu.open = false;
        self.access_menu.home_level = level;
        match self.page().thread_id().map(String::from) {
            Some(thread_id) => {
                self.shown.composer.access = Some(level);
                self.hub.send(HubCall::ThreadSetAccess { thread_id, level });
            }
            None => {
                let mut preferences = agent::store::load_preferences();
                preferences.default_access = level;
                agent::store::save_preferences(&preferences);
            }
        }
        self.redraw(Region::Frame, cx);
    }

    /// Caught before the text box, so a picked number is not typed into the message.
    pub(super) fn on_access_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if !self.access_menu.open || modifiers.control || modifiers.alt || self.access_menu.input.focus_handle(cx).is_focused(window) {
            return;
        }
        if let Some(level) = level_for_key(&event.keystroke.key) {
            self.pick_access(level, cx);
            cx.stop_propagation();
        } else if event.keystroke.key == "escape" {
            self.toggle_access_menu(window, cx);
            cx.stop_propagation();
        }
    }

    fn change_allowed(&mut self, call: HubCall, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = hub.call(call).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(problem) = answer.ok().and_then(|answer| answer.get("error").and_then(|error| error.as_str()).map(String::from)) {
                    this.show_notice(problem);
                }
                this.read_allowed_commands(cx);
            });
        })
        .detach();
    }

    fn allow_typed_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let command = self.access_menu.input.read(cx).value().trim().to_string();
        self.access_menu.adding = false;
        self.access_menu.input.update(cx, |input, cx| input.set_value("", window, cx));
        if let Some(thread_id) = self.page().thread_id().map(String::from).filter(|_| !command.is_empty()) {
            play(Sound::Confirm);
            self.change_allowed(HubCall::AllowCommand { thread_id, command }, cx);
        }
        self.redraw(Region::Frame, cx);
    }

    pub(super) fn render_access_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.access_menu.open {
            return None;
        }
        let picked = self.shown_access();
        let head = h_flex().px(px(8.)).h(px(30.)).items_center().justify_between().child(div().font_weight(FontWeight::SEMIBOLD).child("Access")).child(look::small("every agent", cx));
        let levels: Vec<AnyElement> = LEVELS.iter().enumerate().map(|(index, &level)| self.level_row(index, level, level == picked, cx)).collect();
        let commands = self.page().thread_id().map(String::from).map(|thread_id| self.render_allowed(&thread_id, cx));
        let menu = popover_surface(cx)
            .id("mmwm-access-menu")
            .occlude()
            .w(MENU_WIDTH)
            .p(px(6.))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.access_menu.open = false;
                this.redraw(Region::Frame, cx);
            }))
            .child(head)
            .children(levels)
            .children(commands);
        let placed = div().absolute().bottom(px(78.)).left(px(48.)).child(ui::motion::pop_enter(menu, "mmwm-access-in"));
        Some(deferred(placed).into_any_element())
    }

    fn level_row(&self, index: usize, level: AccessLevel, picked: bool, cx: &mut Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let hover = palette.menu_hover;
        let check = picked.then(|| ui::mirai_icon("check").text_color(look::ink(cx)));
        h_flex()
            .id(("mmwm-access-level", index))
            .h(px(48.))
            .px(px(8.))
            .gap(px(10.))
            .items_center()
            .rounded(tokens::radius_picker_option())
            .cursor_pointer()
            .when(picked, |row| row.bg(palette.menu_selected))
            .when(!picked, move |row| row.hover(move |style| style.bg(hover)))
            .child(v_flex().flex_1().gap(px(2.)).child(div().child(level.label())).child(look::small(level.note(), cx)))
            .children(check)
            .child(look::number((index + 1).to_string(), look::muted(cx), cx))
            .on_click(cx.listener(move |this, _, _, cx| this.pick_access(level, cx)))
            .into_any_element()
    }

    fn render_allowed(&self, thread_id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let allowed = &self.access_menu.allowed;
        let head = h_flex()
            .px(px(8.))
            .h(px(30.))
            .items_center()
            .justify_between()
            .child(look::small(format!("Always allowed in {}", self.shown.composer.project), cx))
            .child(look::number(allowed.len().to_string(), look::muted(cx), cx));
        let rows: Vec<AnyElement> = allowed.iter().enumerate().map(|(index, command)| self.allowed_row(thread_id, index, command, cx)).collect();
        let add = match self.access_menu.adding {
            true => div().px(px(4.)).py(px(4.)).child(Input::new(&self.access_menu.input)).into_any_element(),
            false => h_flex()
                .child(ghost_button("mmwm-access-add", "plus", "Add a command", cx).on_click(cx.listener(|this, _, window, cx| {
                    this.access_menu.adding = true;
                    this.access_menu.input.update(cx, |input, cx| input.focus(window, cx));
                    this.redraw(Region::Frame, cx);
                })))
                .into_any_element(),
        };
        let list = div().id("mmwm-access-commands").max_h(px(160.)).overflow_y_scroll().children(rows);
        v_flex().mt(px(6.)).border_t_1().border_color(look::hairline(cx)).child(head).child(list).child(add)
    }

    fn allowed_row(&self, thread_id: &str, index: usize, command: &str, cx: &mut Context<Self>) -> AnyElement {
        let (thread_id, rule) = (thread_id.to_string(), command.to_string());
        let forget = icon_button(("mmwm-access-forget", index), "close", "Ask again", 22., cx).on_click(cx.listener(move |this, _, _, cx| {
            play(Sound::Removed);
            this.change_allowed(HubCall::ForgetCommand { thread_id: thread_id.clone(), command: rule.clone() }, cx);
        }));
        h_flex()
            .group("mmwm-allowed")
            .h(px(30.))
            .pl(px(8.))
            .pr(px(4.))
            .gap(px(10.))
            .items_center()
            .child(ui::mirai_icon("terminal").text_color(look::muted(cx)))
            .child(look::code(command.to_string(), look::ink(cx), cx).flex_1().min_w_0().truncate())
            .child(div().invisible().group_hover("mmwm-allowed", |style| style.visible()).child(forget))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn number_keys_pick_the_levels() {
        assert_eq!(level_for_key("1"), Some(AccessLevel::ReadOnly));
        assert_eq!(level_for_key("4"), Some(AccessLevel::Full));
        assert_eq!(level_for_key("0"), None);
        assert_eq!(level_for_key("5"), None);
    }
}
