//! Puts a new design on once for people who used Mirai before it. Theme, corners and loader go back to "default",
//! which is the new design; every older theme can still be picked in Settings afterwards.

use super::{Preferences, WorkingAnimation};

/// 2: the v2 redesign (December 2026).
const CURRENT_LOOK: u32 = 2;

pub(super) fn adopt_current_look(preferences: &mut Preferences) {
    if preferences.look_version >= CURRENT_LOOK {
        return;
    }
    preferences.look_version = CURRENT_LOOK;
    preferences.dark_theme_name.clear();
    preferences.light_theme_name.clear();
    preferences.ui_corners.clear();
    preferences.ui_radius = None;
    preferences.working_animation = WorkingAnimation::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_look_is_replaced_once_and_later_choices_stay() {
        let mut preferences = Preferences { dark_theme_name: "GitHub Dark".into(), ui_corners: "sharp".into(), ..Default::default() };
        adopt_current_look(&mut preferences);
        assert!(preferences.dark_theme_name.is_empty() && preferences.ui_corners.is_empty());

        preferences.dark_theme_name = "GitHub Dark".into();
        adopt_current_look(&mut preferences);
        assert_eq!(preferences.dark_theme_name, "GitHub Dark");
    }
}
