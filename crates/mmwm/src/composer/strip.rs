//! The mono line on top of the composer: the project and its branch, and how much is going on there.

use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::kit::plural;
use crate::look;

/// "2 agents, 3 files"; nothing when both are zero.
fn counts(agents: usize, files: usize) -> String {
    [(agents, "agent"), (files, "file")].into_iter().filter(|(count, _)| *count > 0).map(|(count, word)| plural(count, word)).collect::<Vec<_>>().join(", ")
}

impl MmwmWindow {
    pub(super) fn render_strip(&self, cx: &App) -> impl IntoElement + use<> {
        let facts = &self.shown.composer;
        let muted = look::muted(cx);
        let branch = self.branches.of(&self.current_folder()).map(|branch| look::number(branch, muted, cx));
        h_flex()
            .h(px(24.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .child(ui::mirai_icon("sparkle").size(px(12.)).text_color(muted))
            .child(look::number(facts.project.clone(), look::ink(cx), cx))
            .children(branch)
            .child(div().flex_1())
            .child(look::number(counts(facts.workers, facts.files), muted, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::counts;

    #[::core::prelude::v1::test]
    fn zero_counts_are_left_out() {
        assert_eq!(counts(2, 3), "2 agents, 3 files");
        assert_eq!(counts(0, 1), "1 file");
        assert_eq!(counts(0, 0), "");
    }
}
