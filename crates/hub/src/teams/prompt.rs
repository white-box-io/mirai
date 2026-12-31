//! What the leader and the helpers are told about the team, and the note that wakes a member.

use team::{Growth, MemberSpec, RoomPost, Team};

fn member_lines(team: &Team) -> String {
    team.active_members().map(|member| format!("{} ({})", member.name, member.role)).collect::<Vec<_>>().join(", ")
}

pub(super) fn leader_prompt(team: &Team) -> String {
    let growth = match team.growth {
        Growth::AskFirst => " The user approves each new member.",
        Growth::Free => "",
    };
    format!(
        "You lead an agent team in Mirai.\nTask: {task}\nMembers: {members}\n\n\
Split the task, brief members with @Name in the room, and review their work. Your final reply each turn is posted \
to the room, so end with a short status. Write @You to ask the user when unsure. The team_* tools cover posts, \
notes, hand-offs, reviews and members; @all wakes everyone.{growth}",
        task = if team.task.trim().is_empty() { "the user gives it in the room" } else { team.task.as_str() },
        members = member_lines(team),
    )
}

pub(super) fn helper_prompt(team: &Team, name: &str, spec: &MemberSpec) -> String {
    let leader = team.leader().map(|member| member.name.clone()).unwrap_or_else(|| "Leader".into());
    let role = if spec.role.trim().is_empty() { "Helper" } else { spec.role.trim() };
    let reviewer = if role.to_lowercase().contains("review") { " Review files with team_review; only ok findings approve a file." } else { "" };
    format!(
        "You are {name} ({role}) in {leader}'s agent team in Mirai.\nTask: {task}\nYour part: {part}\n\n\
Work only on your part. Your final reply each turn is posted to the room, so end with a short result. \
Write @{leader} or @You when you need something.{reviewer}",
        task = if team.task.trim().is_empty() { "the user gives it in the room" } else { team.task.as_str() },
        part = if spec.task.trim().is_empty() { "wait for the leader's brief in the room" } else { spec.task.trim() },
    )
}

/// The note a mention sends to a member's thread. A reply names the post it answers.
pub(super) fn wake_message(post: &RoomPost, team: &Team) -> String {
    let thread = post.reply_to.and_then(|root| team.room.iter().find(|top| top.id == root)).map(|top| format!(" (replying to #{} by {}: {})", top.id, top.from, top.text)).unwrap_or_default();
    let reply_hint = post.reply_to.unwrap_or(post.id);
    let details = match &post.kind {
        team::PostKind::Review { file, findings, round } => {
            let lines: Vec<String> = findings.iter().map(|finding| format!("- {}: {}{}", finding.severity.label(), finding.text, if finding.at.is_empty() { String::new() } else { format!(" ({})", finding.at) })).collect();
            format!("\nReview of {file}, round {round}:\n{}", lines.join("\n"))
        }
        _ => String::new(),
    };
    format!(
        "Team room, {} wrote #{}{thread}:\n{}{details}\n\nAnswer in your final reply (it goes to the room), or with team_post (reply_to: {reply_hint} keeps it in this thread).",
        post.from, post.id, post.text
    )
}

pub(super) fn request_answered(name: &str, approved: bool, failure: Option<&str>) -> String {
    match (approved, failure) {
        (true, None) => format!("The user approved adding {name}. {name} has joined and got its part."),
        (true, Some(failure)) => format!("The user approved adding {name}, but it could not start: {failure}"),
        (false, _) => format!("The user declined adding {name}. Go on without it."),
    }
}

/// What the new owner of a handed-off task is told.
pub(super) fn handoff_message(task: &str, from: &str, reason: &str, history: &str, files: &[String]) -> String {
    let files = if files.is_empty() { "none yet".to_string() } else { files.join("\n- ") };
    format!(
        "The leader moved a task to you: \"{task}\" (from {from}; {reason}).\n\n{from}'s recent work on it:\n{history}\n\n\
Files {from} changed:\n- {files}\n\nRead those files, then carry the task on. Post in the room when you start."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use team::Member;

    fn team() -> Team {
        let leader = Member { name: "Leader".into(), role: "Leader".into(), thread_id: "t".into(), agent_id: "a".into(), model: None, hue: 45.0, leader: true, removed: false, notes_version: 0 };
        Team::new("team-t", leader, "Ship login", Growth::AskFirst, 8)
    }

    #[test]
    fn prompts_name_the_task_the_members_and_the_rules() {
        let team = team();
        let leader = leader_prompt(&team);
        assert!(leader.contains("Ship login") && leader.contains("Leader (Leader)") && leader.contains("approves each new member"));
        assert!(leader.contains("@all") && leader.len() < 700, "the leader brief stays a few sentences");
        let spec = MemberSpec { name: "API".into(), role: "Backend".into(), task: "the endpoint".into(), ..Default::default() };
        let helper = helper_prompt(&team, "API", &spec);
        assert!(helper.contains("You are API (Backend)") && helper.contains("the endpoint") && helper.contains("@Leader"));
        let reviewer = helper_prompt(&team, "Reviewer", &MemberSpec { name: "Reviewer".into(), role: "Reviewer".into(), ..Default::default() });
        assert!(reviewer.contains("team_review"));
    }

    #[test]
    fn a_reply_wake_names_the_post_it_answers() {
        let mut team = team();
        let top = team.post("Leader", "Plan is up", 1);
        let reply = team.post_reply("You", "@Leader why?", Some(top), 2);
        let post = team.room.iter().find(|post| post.id == reply).unwrap().clone();
        let message = wake_message(&post, &team);
        assert!(message.contains("replying to #1 by Leader") && message.contains("reply_to: 1"));
    }
}
