//! The composer's chips on the left: the shared model chip and its picker (on Home for the thread that does not
//! exist yet), and on Home where the new thread works. Chips are 30 high, 8 px inside, with no arrow.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::draft_choice::DraftChoice;
use crate::kit::{Sound, play};
use crate::look;
use crate::window::regions::Region;

pub(super) fn chip(id: &'static str, icon: AnyElement, label: impl Into<SharedString>, color: Hsla) -> Button {
    let content = h_flex().gap(px(8.)).items_center().child(icon).child(div().text_size(look::TEXT_UI).text_color(color).child(label.into()));
    Button::new(id).ghost().h(px(30.)).px(px(8.)).child(content)
}

pub(super) fn chip_icon(name: &'static str, cx: &App) -> AnyElement {
    ui::mirai_icon(name).size(px(15.)).text_color(look::muted(cx)).into_any_element()
}

impl MmwmWindow {
    /// The same chip and picker as the main window, for the open thread or, on Home, the next one.
    pub(super) fn render_model_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let chip = match self.page().thread_id() {
            Some(thread_id) => crate::model_chip(thread_id, cx),
            None => {
                let view = cx.entity().downgrade();
                let on_pick: crate::OnDraftPick = std::rc::Rc::new(move |choice, cx| {
                    let _ = view.update(cx, |this, cx| this.pick_home_draft(choice, cx));
                });
                crate::draft_model_chip(self.home_draft.clone(), on_pick, cx)
            }
        };
        chip.unwrap_or_else(|| div().into_any_element())
    }

    fn pick_home_draft(&mut self, choice: DraftChoice, cx: &mut Context<Self>) {
        self.home_draft = choice;
        self.refresh_from_hub(cx);
        self.redraw(Region::Frame, cx);
        cx.notify();
    }

    /// Home only: where the new thread works. A worktree is made only when you pick it.
    pub(super) fn render_place_picker(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page().thread_id().is_some() {
            return None;
        }
        let own = self.home_worktree;
        let (icon, label) = if own { ("branch", "New worktree") } else { ("folder", "This folder") };
        let view = cx.entity();
        let menu = chip("mmwm-place", chip_icon(icon, cx), label, look::muted(cx)).tooltip("Where the new thread works").dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
            let choice = |label: &'static str, worktree: bool| {
                let view = view.clone();
                PopupMenuItem::new(label).checked(own == worktree).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        play(Sound::Toggle);
                        this.home_worktree = worktree;
                        cx.notify();
                    })
                })
            };
            ui::picker_menu(menu.item(choice("This folder", false)).item(choice("New worktree, with its own branch and folder", true)))
        });
        Some(menu.into_any_element())
    }
}
