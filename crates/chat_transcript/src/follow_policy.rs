//! When the chat list follows the newest text. Once you scroll up, the list is held in normal mode so
//! nothing the list does on its own can pull you back; only you (bottom, "Latest", sending) resume it.

#[derive(Debug, PartialEq)]
pub enum FollowAction {
    None,
    /// You scrolled away from the bottom: stop following for good.
    Hold,
    /// You are back at the very bottom, or sent a message: follow again.
    Resume,
}

/// `list_following` is what the list reports; `at_end` is `Some(true)` only when it is scrolled to the very end.
pub fn follow_action(held: bool, list_following: bool, at_end: Option<bool>, user_sent: bool) -> FollowAction {
    if held {
        return if user_sent || at_end == Some(true) { FollowAction::Resume } else { FollowAction::None };
    }
    if list_following { FollowAction::None } else { FollowAction::Hold }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_up_holds_the_list() {
        assert_eq!(follow_action(false, false, Some(false), false), FollowAction::Hold);
    }

    #[test]
    fn following_list_is_left_alone() {
        assert_eq!(follow_action(false, true, None, false), FollowAction::None);
    }

    #[test]
    fn held_list_stays_held_while_text_grows() {
        assert_eq!(follow_action(true, false, Some(false), false), FollowAction::None);
        assert_eq!(follow_action(true, true, None, false), FollowAction::None);
    }

    #[test]
    fn held_list_resumes_only_at_the_very_bottom() {
        assert_eq!(follow_action(true, false, Some(true), false), FollowAction::Resume);
        assert_eq!(follow_action(true, false, None, false), FollowAction::None);
    }

    #[test]
    fn sending_a_message_resumes() {
        assert_eq!(follow_action(true, false, Some(false), true), FollowAction::Resume);
    }
}
