//! Team room tools for agents in an agent team: post, read, add and remove members, shared notes, hand-offs and
//! reviews. Other threads get an error.

use super::*;
use super::schemas::{text, tool};

pub(super) const NAMES: &[&str] = &[
    "team_post", "team_read", "team_add_member", "team_remove_member", "team_note_add", "team_note_done", "team_note_remove", "team_handoff", "team_review",
];

fn integer(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

pub(super) fn schemas() -> Vec<Value> {
    vec![
        tool(
            "team_post",
            "Agent teams only: post in the team room. Write @Name to wake a member, @You to ask the user, @all for everyone, @role (e.g. @backend) for a role; a post with no @ wakes nobody. Your final reply of each turn is posted for you, so use this only mid-turn.",
            &["text"],
            json!({ "text": text("The message, short. @Name mentions wake that member."), "reply_to": integer("Optional: the #id of the post you answer; the reply hangs under it") }),
        ),
        tool(
            "team_read",
            "Agent teams only: the team's members and the room posts after `since` (a post id; 0 = the latest 40).",
            &[],
            json!({ "since": integer("Last post id you saw; 0 for the latest posts") }),
        ),
        tool(
            "team_add_member",
            "Agent team leader only: add a helper. With the user's 'Ask me first' setting this waits for their approval in the room and you get a message when they answer.",
            &["role", "task"],
            json!({
                "name": text("Short name used for @mentions, e.g. API. Default: the role."),
                "role": text("One or two words, e.g. Backend, Tester"),
                "task": text("The helper's part of the work, with the context it needs"),
                "agent_id": text("Optional account id or provider (codex, opencode, …); default: the best free account"),
                "model": text("Optional model id")
            }),
        ),
        tool(
            "team_remove_member",
            "Agent team leader only: take a helper off the team. Its turn stops and its thread is archived.",
            &["name"],
            json!({ "name": text("The member's name") }),
        ),
        tool(
            "team_note_add",
            "Agent teams only: add a shared note every member reads (the team's memory). kind: decision (pushed to running members at once), fact, or todo (owner = only that member is sent it). Keep it one short line.",
            &["kind", "text"],
            json!({ "kind": text("decision, fact or todo"), "text": text("The note, one short line"), "owner": text("Optional, todo only: the member it is for") }),
        ),
        tool("team_note_done", "Agent teams only: tick (or un-tick) a to-do note.", &["id"], json!({ "id": integer("The note's #id"), "done": { "type": "boolean", "description": "Default true" } })),
        tool("team_note_remove", "Agent teams only: remove a note (the leader merges or removes old notes near the limit).", &["id"], json!({ "id": integer("The note's #id") })),
        tool(
            "team_handoff",
            "Agent team leader only: move a task from one member to another (e.g. the first is stuck). The room shows it; the new owner gets the old owner's recent work and changed files; the old owner is told to stop.",
            &["task", "from", "to"],
            json!({ "task": text("The task, short, e.g. \"Remember me\""), "from": text("Member who had it"), "to": text("Member who takes it"), "reason": text("Why, a few words, e.g. UI was stuck") }),
        ),
        tool(
            "team_review",
            "Agent teams (reviewer): post your review of one file. Findings with severity must or should ask for changes and wake the leader; with only ok findings (or none) the file is approved.",
            &["file"],
            json!({
                "file": text("The file reviewed, e.g. refresh.ts"),
                "text": text("One line before the findings, e.g. Two things before this goes in."),
                "findings": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": { "severity": text("must, should or ok"), "text": text("The finding, one line"), "at": text("Optional file:line") },
                        "required": ["severity", "text"]
                    }
                }
            }),
        ),
    ]
}

fn spec_from(arguments: &Value) -> ::team::MemberSpec {
    let text_of = |key: &str| arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()).map(String::from);
    ::team::MemberSpec {
        name: text_of("name").unwrap_or_default(),
        role: text_of("role").unwrap_or_default(),
        agent_id: text_of("agent_id"),
        model: text_of("model"),
        effort: text_of("effort"),
        task: text_of("task").unwrap_or_default(),
    }
}

fn findings_from(arguments: &Value) -> Vec<::team::Finding> {
    let Some(items) = arguments.get("findings").and_then(Value::as_array) else { return Vec::new() };
    items
        .iter()
        .map(|item| {
            let field = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
            ::team::Finding { severity: ::team::Severity::from_label(&field("severity")), text: field("text"), at: field("at") }
        })
        .collect()
}

pub(super) async fn run(hub: &HubHandle, name: &str, arguments: &Value, caller_thread: Option<&str>) -> Result<Value> {
    let Some(caller) = caller_thread.map(String::from) else { return Ok(json!({ "error": format!("{name} works only from a Mirai team thread") })) };
    let text_of = |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let number = |key: &str| arguments.get(key).and_then(Value::as_u64);
    let call = match name {
        "team_post" => HubCall::TeamPost { team_id: None, caller_thread: Some(caller), text: text_of("text"), reply_to: number("reply_to") },
        "team_read" => HubCall::TeamRead { team_id: None, caller_thread: Some(caller), since: number("since").unwrap_or(0) },
        "team_add_member" => HubCall::TeamAddMember { team_id: None, caller_thread: Some(caller), spec: spec_from(arguments) },
        "team_note_add" => HubCall::TeamNoteAdd {
            team_id: None,
            caller_thread: Some(caller),
            kind: ::team::NoteKind::from_label(&text_of("kind")),
            text: text_of("text"),
            owner: Some(text_of("owner")).filter(|owner| !owner.trim().is_empty()),
        },
        "team_note_done" => HubCall::TeamNoteDone { team_id: None, caller_thread: Some(caller), note_id: number("id").unwrap_or(0), done: arguments.get("done").and_then(Value::as_bool).unwrap_or(true) },
        "team_note_remove" => HubCall::TeamNoteRemove { team_id: None, caller_thread: Some(caller), note_id: number("id").unwrap_or(0) },
        "team_handoff" => HubCall::TeamHandoff { caller_thread: caller, task: text_of("task"), from: text_of("from"), to: text_of("to"), reason: text_of("reason") },
        "team_review" => HubCall::TeamReview { caller_thread: caller, file: text_of("file"), text: text_of("text"), findings: findings_from(arguments) },
        _ => HubCall::TeamRemoveMember { team_id: None, caller_thread: Some(caller), name: text_of("name") },
    };
    hub.call(call).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_has_a_schema() {
        let listed: Vec<String> = schemas().iter().map(|schema| schema["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(listed, NAMES);
        assert!(NAMES.iter().all(|name| paths::mirai_servers::server_of(name).is_empty()));
    }

    #[test]
    fn member_spec_trims_and_drops_empty_fields() {
        let spec = spec_from(&json!({ "role": " Tester ", "task": "test login", "agent_id": "" }));
        assert_eq!((spec.role.as_str(), spec.task.as_str(), spec.agent_id), ("Tester", "test login", None));
    }

    #[test]
    fn findings_read_their_severity_words() {
        let findings = findings_from(&json!({ "findings": [{ "severity": "must", "text": "SameSite", "at": "refresh.ts:42" }, { "severity": "ok", "text": "codes" }] }));
        assert_eq!(findings[0].severity, ::team::Severity::MustFix);
        assert_eq!(findings[1].severity, ::team::Severity::LooksGood);
        assert_eq!(findings[0].at, "refresh.ts:42");
    }
}
