use super::*;

/// Red for failures, green for finished work, plain for the rest. Read from the words, so every
/// existing notice gets a fitting toast without each caller choosing.
#[derive(Debug, PartialEq)]
pub(super) enum NoticeKind {
    Error,
    Success,
    Warning,
    Info,
}

pub(super) fn notice_kind(message: &str) -> NoticeKind {
    let lower = message.to_lowercase();
    let is_error = ["fail", "error", "could not", "cannot", "skipped", "not allowed", "refused", "not linked", "not found", "denied"].iter().any(|word| lower.contains(word));
    let is_success = ["uploaded", "downloaded", "saved", "backed up", "restarted", "created", "verified", "stays local"].iter().any(|word| lower.contains(word));
    if lower.contains("not uploaded") || lower.contains("busy") {
        return NoticeKind::Warning;
    }
    match (is_error, is_success) {
        (true, _) => NoticeKind::Error,
        (false, true) => NoticeKind::Success,
        _ => NoticeKind::Info,
    }
}

pub(super) fn toast_for(message: &str) -> gpui_kit::component::notification::Notification {
    use gpui_kit::component::notification::Notification;
    match notice_kind(message) {
        NoticeKind::Error => Notification::error(message.to_string()),
        NoticeKind::Success => Notification::success(message.to_string()),
        NoticeKind::Warning => Notification::warning(message.to_string()),
        NoticeKind::Info => Notification::info(message.to_string()),
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn notices_get_the_right_colour() {
        assert_eq!(notice_kind("Downloading folder failed: CMDA/new not found on the server"), NoticeKind::Error);
        assert_eq!(notice_kind("Uploaded 3 file(s), verified"), NoticeKind::Success);
        assert_eq!(notice_kind("Uploaded 2; 1 not uploaded (hover the red mark for why)"), NoticeKind::Warning);
        assert_eq!(notice_kind("Uploading 3 file(s)..."), NoticeKind::Info);
    }
}

impl MiraiWindow {
    /// Each new status-bar notice also pops as a toast (deferred: never push while drawing).
    pub(super) fn toast_new_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notice = self.hub.read().notice.clone();
        if notice.is_none() {
            self.last_toast = None;
            return;
        }
        if notice == self.last_toast {
            return;
        }
        self.last_toast = notice.clone();
        let Some(message) = notice else { return };
        self.notice_center.record(message.clone());
        window.defer(cx, move |window, cx| gpui_kit::component::WindowExt::push_notification(window, toast_for(&message), cx));
    }
}

/// Small helper so background tasks can leave a one-line note in the status bar.
pub(crate) trait NoticeExt {
    fn read_notice(&self, message: String);
}

impl NoticeExt for HubHandle {
    fn read_notice(&self, message: String) {
        self.read().notice = Some(message);
    }
}
