//! The mono strip on top of the composer: `✦ mirai`, a dotted ASCII fill, and `[ 2 agents · 4 files ]`.

use agent::thread::Review;
use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::details::worker_count;
use crate::look;

const DOTTED_FILL: &str = "·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.·:·.";

fn plural(count: usize, word: &str) -> String {
    if count == 1 { format!("1 {word}") } else { format!("{count} {word}s") }
}

impl MmwmWindow {
    /// On a thread: its workers and changed files. On Home: agents running in the project and files waiting for review there.
    fn strip_counts(&self) -> (usize, usize) {
        let hub = self.hub.read();
        if let Some(thread) = self.page().thread_id().and_then(|thread_id| hub.thread(thread_id)) {
            return (worker_count(&hub, &thread.id), thread.changes.len());
        }
        let folder = self.current_folder();
        let in_project = || hub.threads.iter().filter(|thread| agent::projects::same_folder(&thread.cwd, &folder));
        let running = in_project().filter(|thread| crate::data::thread_status::status_of(thread) == crate::data::thread_status::ThreadStatus::Working).count();
        let files = in_project().filter(|thread| thread.review == Review::Waiting).map(|thread| thread.changes.len()).sum();
        (running, files)
    }

    pub(super) fn render_strip(&self, cx: &App) -> impl IntoElement + use<> {
        let (agents, files) = self.strip_counts();
        h_flex()
            .px(px(10.))
            .pt(px(2.))
            .gap(px(8.))
            .items_center()
            .font_family(look::mono(cx))
            .text_size(px(10.5))
            .child(div().flex_none().text_color(look::ink(cx).opacity(0.72)).child("✦ mirai"))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_color(look::faint(cx)).child(DOTTED_FILL))
            .child(div().flex_none().text_color(look::muted(cx)).child(format!("[ {} · {} ]", plural(agents, "agent"), plural(files, "file"))))
    }
}
