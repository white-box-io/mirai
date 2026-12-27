//! The row on the message box's frame: the project, where a new thread works, its branch, and how much is going
//! on there.

use gpui_kit::*;
use ui::kit::composer::{context_chip, context_note, context_row};

use crate::MmwmWindow;
use crate::kit::plural;

/// "2 agents, 3 files"; nothing when both are zero.
fn counts(agents: usize, files: usize) -> String {
    [(agents, "agent"), (files, "file")].into_iter().filter(|(count, _)| *count > 0).map(|(count, word)| plural(count, word)).collect::<Vec<_>>().join(", ")
}

impl MmwmWindow {
    pub(super) fn render_context_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let facts = &self.shown.composer;
        let project = context_chip("mmwm-context-project", "folder", facts.project.clone(), false, cx);
        let branch = self.branches.of(&self.current_folder()).map(|branch| context_chip("mmwm-context-branch", "branch", branch, false, cx));
        context_row()
            .child(project)
            .children(self.render_place_picker(cx))
            .children(branch)
            .child(div().flex_1())
            .child(context_note(counts(facts.workers, facts.files), cx))
            .into_any_element()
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
