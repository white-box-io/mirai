//! What the leader and the helpers are told about the team, and the note that wakes a member.

use team::{AGENT_WAKES_BEFORE_PAUSE, Growth, MemberSpec, RoomPost, TURN_POST_CHARS, Team};

fn member_lines(team: &Team) -> String {
    team.active_members().map(|member| format!("- {} ({})", member.name, member.role)).collect::<Vec<_>>().join("\n")
}

/// Rules every member follows: the room, replies, notes, hand-offs and file conflicts.
fn shared_rules(leader: &str) -> String {
    format!(
        "- Write @Name to wake a member, @{leader} for the leader, @You to ask the user, @all for everyone, @role (e.g. \
@backend) for every member with that role. A post with no @ wakes nobody.\n\
- To answer one post, use team_post with reply_to (its #id from team_read); the reply hangs under it in the room.\n\
- Name files as paths (src/auth/session.ts:42); the room turns them into links.\n\
- Shared notes are the team's memory and come with your turns. Record a decision or a fact others need with \
team_note_add {{ kind: decision|fact|todo, text, owner? }}; tick a to-do with team_note_done.\n\
- If another member is editing a file you are about to change, Mirai pauses you on that file and tells you; wait \
for the release message and build on top of their change."
    )
}

pub(super) fn leader_prompt(team: &Team) -> String {
    let growth = match team.growth {
        Growth::AskFirst => "The user approves each new member in the room, so team_add_member waits for them.",
        Growth::Free => "You may add members freely.",
    };
    let leader = team.leader().map(|member| member.name.clone()).unwrap_or_else(|| "Leader".into());
    format!(
        "You lead an agent team in Mirai.\n\nTeam task: {task}\n\nMembers now:\n{members}\n\n\
How the team works:\n\
- Your helpers are worker threads under you. Split the task, give each one a clear part, and review their work \
(thread_read, thread_diff, review_fix) like any worker.\n\
- You all talk in the team room. Your final reply of every turn is posted there (first {chars} characters), so end \
each turn with a short status. Use team_post only to post in the middle of a turn; team_read shows posts you missed.\n\
{rules}\n\
- Keep each member's plan current: members' plan steps show in the room's Plan tab.\n\
- When a member is stuck, move its task with team_handoff {{ task, from, to, reason }}: the new owner gets the history \
and the files. Only you hand off.\n\
- A member with the Reviewer role reviews files with team_review; send its findings back to the author until it \
approves.\n\
- Room messages and user messages can arrive inside tool results while you work; act on them. Between big steps, \
call team_read.\n\
- Add a member with team_add_member {{ name, role, task, agent_id?, model? }}; take one off with team_remove_member. \
{growth} The team holds at most {max} members.\n\
- Don't wake members without need: after {wakes} wakes between agents with no post from the user, the team pauses \
until the user writes.\n\nStart now: plan the split, then add or brief the members.",
        task = team.task,
        members = member_lines(team),
        chars = TURN_POST_CHARS,
        rules = shared_rules(&leader),
        max = team.max_size,
        wakes = AGENT_WAKES_BEFORE_PAUSE,
    )
}

pub(super) fn helper_prompt(team: &Team, name: &str, spec: &MemberSpec) -> String {
    let leader = team.leader().map(|member| member.name.clone()).unwrap_or_else(|| "Leader".into());
    let role = if spec.role.trim().is_empty() { "Helper" } else { spec.role.trim() };
    let reviewer = if role.to_lowercase().contains("review") {
        "\n- You are the reviewer: review each file you are asked to with team_review { file, text, findings: [{ severity: \
must|should|ok, text, at: \"file:line\" }] }. When nothing must or should be fixed, call it with only ok findings (or \
none): that approves the file."
    } else {
        ""
    };
    format!(
        "You are {name} ({role}) in an agent team in Mirai, led by {leader}.\n\nTeam task: {task}\n\nYour part: {part}\n\n\
How the team works:\n\
- Your final reply of every turn is posted to the team room (first {chars} characters), so end each turn with a short \
result.\n\
{rules}\n\
- Keep a short plan of your steps (the plan/todo tool your agent has): it shows in the room's Plan tab.\n\
- team_post posts in the middle of a turn; team_read shows posts you missed.\n\
- Room messages can arrive inside tool results while you work; act on them. Between big steps, call team_read.\n\
- Work only on your part. Say in your reply when it is done or when you are blocked.{reviewer}",
        task = if team.task.trim().is_empty() { "the user gives it in the room" } else { team.task.as_str() },
        part = if spec.task.trim().is_empty() { "wait for the leader's brief in the room" } else { spec.task.trim() },
        chars = TURN_POST_CHARS,
        rules = shared_rules(&leader),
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
        assert!(leader.contains("Ship login") && leader.contains("- Leader (Leader)") && leader.contains("approves each new member"));
        assert!(leader.contains("team_handoff") && leader.contains("@all"));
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
