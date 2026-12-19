//! Which hue a room post's author has; the colours themselves come from `ui::kit::team_avatar`.

/// A member's own hue, or yours (also used for Mirai's notes).
pub(super) fn hue_of(team: &team::Team, from: &str) -> f32 {
    if from == team::YOU {
        return team::YOU_HUE;
    }
    team.members.iter().find(|member| member.name == from).map(|member| member.hue).unwrap_or(team::YOU_HUE)
}
