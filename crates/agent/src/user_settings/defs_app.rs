//! Appearance, corners and sound settings.

use super::definition::{NumberRange, SettingDef, choice_def, number_def, switch_def};
use crate::store::WorkingAnimation;

pub const CORNER_CHOICES: [&str; 3] = ["sharp", "soft", "round"];
pub const WORKING_ANIMATIONS: [&str; 2] = ["drive", "bloom"];
pub const UPDATE_MODES: [&str; 3] = ["auto", "notify", "off"];
pub const DEFAULT_SOUND_VOLUME: f64 = 60.;
pub const TEAM_GROWTH_CHOICES: [&str; 2] = ["ask", "free"];
pub const DEFAULT_TEAM_SIZE: f64 = 8.;

const RADIUS_RANGE: NumberRange = NumberRange { min: 0., max: 24., step: 1. };
const VOLUME_RANGE: NumberRange = NumberRange { min: 0., max: 100., step: 10. };
const TEAM_SIZE_RANGE: NumberRange = NumberRange { min: 2., max: 16., step: 1. };

fn animation_name(animation: WorkingAnimation) -> String {
    match animation {
        WorkingAnimation::Drive => "drive".to_string(),
        WorkingAnimation::Bloom => "bloom".to_string(),
    }
}

fn animation_from_name(name: &str) -> WorkingAnimation {
    if name == "bloom" { WorkingAnimation::Bloom } else { WorkingAnimation::Drive }
}

fn corners_name(stored: &str) -> String {
    if stored.is_empty() { "sharp".to_string() } else { stored.to_string() }
}

pub fn app_defs() -> Vec<SettingDef> {
    vec![
        choice_def("ui.corners", &CORNER_CHOICES, |p| corners_name(&p.ui_corners), |p, value| p.ui_corners = value),
        number_def("ui.radius", RADIUS_RANGE, |p| p.ui_radius.unwrap_or(0.) as f64, |p, value| p.ui_radius = (value > 0.).then_some(value as f32)),
        switch_def("workbench.chatOnLeft", |p| p.dock_on_left, |p, on| p.dock_on_left = on),
        switch_def("workbench.emptyChatBackdrop", |p| !p.hide_empty_chat_backdrop, |p, on| p.hide_empty_chat_backdrop = !on),
        switch_def("workbench.threadBackdrop", |p| !p.hide_thread_backdrop, |p, on| p.hide_thread_backdrop = !on),
        choice_def("workbench.workingAnimation", &WORKING_ANIMATIONS, |p| animation_name(p.working_animation), |p, value| p.working_animation = animation_from_name(&value)),
        choice_def("update.mode", &UPDATE_MODES, |p| if p.update_mode.is_empty() { "auto".to_string() } else { p.update_mode.clone() }, |p, value| p.update_mode = value),
        switch_def("sounds.enabled", |p| !p.ui_sounds_off, |p, on| p.ui_sounds_off = !on),
        number_def("sounds.volume", VOLUME_RANGE, |p| p.ui_volume.map_or(DEFAULT_SOUND_VOLUME, |volume| volume as f64), |p, value| p.ui_volume = Some(value as u8)),
        choice_def("team.growth", &TEAM_GROWTH_CHOICES, |p| if p.team_growth.is_empty() { "ask".to_string() } else { p.team_growth.clone() }, |p, value| p.team_growth = value),
        number_def("team.maxSize", TEAM_SIZE_RANGE, |p| p.team_max_size.map_or(DEFAULT_TEAM_SIZE, |size| size as f64), |p, value| p.team_max_size = Some(value as u8)),
    ]
}
