//! The user agents the picker offers. The first entry is the browser's own (empty text means "restore").

pub(super) struct UserAgentChoice {
    pub label: &'static str,
    pub text: &'static str,
}

pub(super) const CHOICES: [UserAgentChoice; 5] = [
    UserAgentChoice { label: "Default", text: "" },
    UserAgentChoice {
        label: "Chrome on Android",
        text: "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
    },
    UserAgentChoice {
        label: "iPhone Safari",
        text: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
    },
    UserAgentChoice {
        label: "iPad",
        text: "Mozilla/5.0 (iPad; CPU OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
    },
    UserAgentChoice { label: "Firefox on desktop", text: "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:133.0) Gecko/20100101 Firefox/133.0" },
];

/// Which choice is active: the one whose text is the current user agent, else Default.
pub(super) fn selected_index(current: &str) -> usize {
    CHOICES.iter().skip(1).position(|choice| choice.text == current).map_or(0, |index| index + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn list_has_the_five_choices_and_default_is_first() {
        assert_eq!(CHOICES.len(), 5);
        assert_eq!(CHOICES[0].label, "Default");
        assert!(CHOICES[0].text.is_empty());
        assert!(CHOICES.iter().skip(1).all(|choice| choice.text.starts_with("Mozilla/5.0")));
    }

    #[::core::prelude::v1::test]
    fn the_matching_choice_is_selected_and_unknown_means_default() {
        assert_eq!(selected_index(CHOICES[3].text), 3);
        assert_eq!(selected_index("Mozilla/5.0 Edg/130"), 0);
        assert_eq!(selected_index(""), 0);
    }
}
