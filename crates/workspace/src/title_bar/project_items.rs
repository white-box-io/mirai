//! The left side of the bar: mark, workspace and project pills, branch pill and the menu button.

use gpui_kit::component::h_flex;
use gpui_kit::*;
use ui::kit::shell::icon_button::bar_separator;
use ui::kit::shell::title_bar::{PillTone, brand_slot, pill_slash, title_pill};

use crate::keymap::{KEY_CONTEXT, ShowSourceControl};
use crate::{MiraiWindow, short_folder_name};

/// A slot that may shrink, so long names are cut before they reach the search pill.
fn shrinking(child: impl IntoElement) -> Div {
    div().flex().min_w_0().overflow_hidden().child(child)
}

impl MiraiWindow {
    pub(super) fn render_title_left(&self, cx: &mut Context<Self>) -> Div {
        let project_name = self.hub.read().project_for_folder(&self.project_root).map(|(_, name)| name).unwrap_or_else(|| short_folder_name(&self.project_root));
        h_flex()
            .min_w_0()
            .overflow_hidden()
            .items_center()
            .gap(px(8.))
            .child(brand_slot(crate::mirai_mark::mirai_mark(px(16.), cx)))
            .child(shrinking(self.render_title_workspace_switcher(cx)))
            .child(pill_slash(cx))
            .child(shrinking(self.render_title_project_switcher(project_name, cx)))
            .child(bar_separator(cx))
            .children(self.render_branch_pill(cx).map(shrinking))
            .child(div().flex_none().ml(px(-4.)).child(self.render_app_menu_button(cx)))
    }

    /// Only inside a git repo; opens the git view.
    fn render_branch_pill(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let branch = self.git_branch.clone()?;
        let pill = title_pill("title-branch", Some("branch"), branch, false, PillTone::Quiet, cx)
            .tooltip_with_action("Source control", &ShowSourceControl, Some(KEY_CONTEXT))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| this.show_git_panel(cx)));
        Some(pill)
    }
}
