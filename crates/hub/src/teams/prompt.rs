//! What the leader and the helpers are told about the team, and the note that wakes a member.

use team::{AGENT_WAKES_BEFORE_PAUSE, Growth, MemberSpec, RoomPost, TURN_POST_CHARS, Team};

fn member_lines(team: &Team) -> String {
    team.active_members().map(|member| format!("- {} ({})", member.name, member.role)).collect::<Vec<_>>().join("\n")
}

pub(super) fn leader_prompt(team: &Team) -> String {
    let growth = match team.growth {
        Growth::AskFirst => "The user approves each new member in the room, so team_add_member waits for them.",
        Growth::Free => "You may add members freely.",
    };
    format!(
        "You lead an agent team in Mirai.\n\nTeam task: {task}\n\nMembers now:\n{members}\n\n\
How the team works:\n\
- Your helpers are worker threads under you. Split the task, give each one a clear part, and review their work \
(thread_read, thread_diff, review_fix) like any worker.\n\
- You all talk in the team room. Your final reply of every turn is posted there (first {chars} characters), so end \
each turn with a short status. Use team_post only to post in the middle of a turn; team_read shows posts you missed.\n\
- Write @Name to wake a member and @You to ask the user. A post with no @ wakes nobody.\n\
- Room messages and user messages can arrive inside tool results while you work; act on them. Between big steps, \
call team_read.\n\
- Add a member with team_add_member {{ name, role, task, agent_id?, model? }}; take one off with team_remove_member. \
{growth} The team holds at most {max} members.\n\
- Don't wake members without need: after {wakes} wakes between agents with no post from the user, the team pauses \
until the user writes.\n\nStart now: plan the split, then add or brief the members.",
        task = team.task,
        members = member_lines(team),
        chars = TURN_POST_CHARS,
        max = team.max_size,
        wakes = AGENT_WAKES_BEFORE_PAUSE,
    )
}

pub(super) fn helper_prompt(team: &Team, name: &str, spec: &MemberSpec) -> String {
    let leader = team.leader().map(|member| member.name.clone()).unwrap_or_else(|| "Leader".into());
    let role = if spec.role.trim().is_empty() { "Helper" } else { spec.role.trim() };
    format!(
        "You are {name} ({role}) in an agent team in Mirai, led by {leader}.\n\nTeam task: {task}\n\nYour part: {part}\n\n\
How the team works:\n\
- Your final reply of every turn is posted to the team room (first {chars} characters), so end each turn with a short \
result. Write @{leader} for the leader, @Name for another member, @You for the user.\n\
- team_post posts in the middle of a turn; team_read shows posts you missed.\n\
- Room messages can arrive inside tool results while you work; act on them. Between big steps, call team_read.\n\
- Work only on your part. Say in your reply when it is done or when you are blocked.",
        task = team.task,
        part = if spec.task.trim().is_empty() { "wait for the leader's brief in the room" } else { spec.task.trim() },
        chars = TURN_POST_CHARS,
    )
}

/// The note a mention sends to a member's thread.
pub(super) fn wake_message(post: &RoomPost) -> String {
    format!("Team room, {} wrote:\n{}\n\nAnswer in your final reply (it goes to the room), or with team_post.", post.from, post.text)
}

pub(super) fn request_answered(name: &str, approved: bool, failure: Option<&str>) -> String {
    match (approved, failure) {
        (true, None) => format!("The user approved adding {name}. {name} has joined and got its part."),
        (true, Some(failure)) => format!("The user approved adding {name}, but it could not start: {failure}"),
        (false, _) => format!("The user declined adding {name}. Go on without it."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use team::Member;

    fn team() -> Team {
        let leader = Member { name: "Leader".into(), role: "Leader".into(), thread_id: "t".into(), agent_id: "a".into(), model: None, hue: 45.0, leader: true, removed: false };
        Team::new("team-t", leader, "Ship login", Growth::AskFirst, 8)
    }

    #[test]
    fn prompts_name_the_task_the_members_and_the_rules() {
        let team = team();
        let leader = leader_prompt(&team);
        assert!(leader.contains("Ship login") && leader.contains("- Leader (Leader)") && leader.contains("approves each new member"));
        let spec = MemberSpec { name: "API".into(), role: "Backend".into(), task: "the endpoint".into(), ..Default::default() };
        let helper = helper_prompt(&team, "API", &spec);
        assert!(helper.contains("You are API (Backend)") && helper.contains("@Leader") && helper.contains("the endpoint"));
    }
}
