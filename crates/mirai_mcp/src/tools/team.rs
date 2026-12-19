//! Team room tools for agents in an agent team: post, read, add and remove members. Other threads get an error.

use super::*;
use super::schemas::{text, tool};

pub(super) const NAMES: &[&str] = &["team_post", "team_read", "team_add_member", "team_remove_member"];

pub(super) fn schemas() -> Vec<Value> {
    vec![
        tool(
            "team_post",
            "Agent teams only: post in the team room. Write @Name to wake a member, @You to ask the user; a post with no @ wakes nobody. Your final reply of each turn is posted for you, so use this only mid-turn.",
            &["text"],
            json!({ "text": text("The message, short. @Name mentions wake that member.") }),
        ),
        tool(
            "team_read",
            "Agent teams only: the team's members and the room posts after `since` (a post id; 0 = the latest 40).",
            &[],
            json!({ "since": { "type": "integer", "description": "Last post id you saw; 0 for the latest posts" } }),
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
    ]
}

fn spec_from(arguments: &Value) -> ::team::MemberSpec {
    let text_of = |key: &str| arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()).map(String::from);
    ::team::MemberSpec {
        name: text_of("name").unwrap_or_default(),
        role: text_of("role").unwrap_or_default(),
        agent_id: text_of("agent_id"),
        model: text_of("model"),
        task: text_of("task").unwrap_or_default(),
    }
}

pub(super) async fn run(hub: &HubHandle, name: &str, arguments: &Value, caller_thread: Option<&str>) -> Result<Value> {
    let Some(caller) = caller_thread.map(String::from) else { return Ok(json!({ "error": format!("{name} works only from a Mirai team thread") })) };
    let text_of = |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let call = match name {
        "team_post" => HubCall::TeamPost { team_id: None, caller_thread: Some(caller), text: text_of("text") },
        "team_read" => HubCall::TeamRead { team_id: None, caller_thread: Some(caller), since: arguments.get("since").and_then(Value::as_u64).unwrap_or(0) },
        "team_add_member" => HubCall::TeamAddMember { team_id: None, caller_thread: Some(caller), spec: spec_from(arguments) },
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
}
