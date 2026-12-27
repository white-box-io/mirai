//! Step 4: pick light, dark or the system look. Applies at once and can be changed later in Settings.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::screen::{ButtonSpec, Screen};
use super::tokens::{hairline, live_color, stage_card};
use super::Action;
use crate::MiraiWindow;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Appearance {
    Light,
    Dark,
    System,
}

const CHOICES: [(Appearance, &str); 3] = [(Appearance::Light, "Light"), (Appearance::Dark, "Dark"), (Appearance::System, "System")];

/// Synara's neutral-900 and white, for the preview swatches.
fn swatch_colors(appearance: Appearance) -> (Hsla, Hsla) {
    let light = (rgb(0xFFFFFF).into(), rgb(0x171717).into());
    let dark = (rgb(0x171717).into(), rgb(0xF5F5F5).into());
    match appearance {
        Appearance::Light => light,
        Appearance::Dark => dark,
        Appearance::System => light,
    }
}

impl MiraiWindow {
    pub(super) fn appearance_screen(&self, number: String, cx: &mut Context<Self>) -> Screen {
        let mut screen = Screen::new("Make it yours.", "Pick a look", "Choose light, dark or follow your system. You can change it later in Settings.");
        screen.number = Some(number);
        screen.secondary = Some(ButtonSpec::outline("Back", Action::Back));
        screen.primary = Some(ButtonSpec::primary("Continue", Action::Next));
        let cards = CHOICES.iter().map(|(appearance, label)| self.appearance_card(*appearance, label, cx));
        screen.stage = Some(h_flex().flex_wrap().gap(px(24.)).px(px(32.)).py(px(32.)).children(cards).into_any_element());
        screen
    }

    fn appearance_card(&self, appearance: Appearance, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.onboarding.appearance == appearance;
        let theme = cx.theme().clone();
        let (background, text) = swatch_colors(appearance);
        let swatch = div()
            .relative()
            .h(px(112.))
            .w_full()
            .flex()
            .items_end()
            .p(px(12.))
            .rounded(ui::kit::scale::radius_none())
            .border_1()
            .border_color(hairline(cx))
            .overflow_hidden()
            .bg(background)
            .text_size(ui::synara::ui_sm_size(cx))
            .text_color(text)
            .when(appearance == Appearance::System, |swatch| {
                let (dark_background, _) = swatch_colors(Appearance::Dark);
                swatch.child(div().absolute().top_0().right_0().bottom_0().w(relative(0.5)).bg(dark_background)).child(div().relative().child("Aa"))
            })
            .when(appearance != Appearance::System, |swatch| swatch.child("Aa"));
        let card = stage_card(cx)
            .id(format!("onboarding-appearance-{label}"))
            .w(px(260.))
            .gap(px(12.))
            .p(px(12.))
            .cursor_pointer()
            .child(swatch)
            .child(div().text_size(ui::synara::ui_lg_size(cx)).text_color(theme.foreground).child(label))
            .on_click(cx.listener(move |this, _, window, cx| this.onboarding_do(Action::ChooseAppearance(appearance), window, cx)));
        let ring = if selected { live_color(cx) } else { gpui_kit::transparent_black() };
        v_flex().rounded(ui::kit::tokens::radius_2xl()).border_2().border_color(ring).child(card).into_any_element()
    }

    pub(super) fn choose_appearance(&mut self, appearance: Appearance, window: &Window, cx: &mut Context<Self>) {
        self.onboarding.appearance = appearance;
        let dark = match appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        };
        if theme::is_dark(cx) != dark {
            self.hub.send(hub::HubCall::SetTheme { dark });
            theme::set_dark(dark, cx);
        }
        cx.notify();
    }
}
