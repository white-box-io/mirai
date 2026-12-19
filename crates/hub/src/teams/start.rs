//! Starting a team (its leader thread and the first members) and starting one member as a worker of the leader.

use serde_json::{Value, json};
use team::{Growth, Member, MemberSpec, PostKind, RoomPost, Team, hue_for_member};

use super::{now, prompt};
use crate::Hub;
use crate::calls::{error, windows_folder};

/// The most members a team may be set to hold, whatever the setting says.
const MAX_SIZE_CAP: usize = 16;
const TITLE_CHARS: usize = 60;

fn short_title(task: &str) -> String {
    let first_line = task.lines().next().unwrap_or_default().trim();
    let mut title: String = first_line.chars().take(TITLE_CHARS).collect();
    if first_line.chars().count() > TITLE_CHARS {
        title.push('…');
    }
    format!("Team · {title}")
}

impl Hub {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn team_start(&mut self, task: String, cwd: Option<String>, leader_agent: Option<String>, leader_model: Option<String>, members: Vec<MemberSpec>, growth: Growth, max_size: usize) -> Value {
        if task.trim().is_empty() {
            return error("a team needs a task");
        }
        let agent_index = match leader_agent.filter(|id| !id.is_empty()) {
            Some(agent_id) => match self.agent_by_id_or_pick(&agent_id) {
                Some(agent_index) => agent_index,
                None => return error(format!("no free agent for '{agent_id}'")),
            },
            None => self.default_agent,
        };
        if agent_index >= self.pool.agent_count() {
            return error("no agents yet: add an account in Settings → Accounts");
        }
        if self.pool.agent(agent_index).spec.terminal_only {
            return error("that account runs only in a terminal tab, so it cannot lead a team");
        }
        let cwd = cwd.map(|folder| windows_folder(&folder)).unwrap_or_else(|| self.working_folder.clone());
        let thread_index = self.new_thread_in(agent_index, cwd);
        if leader_model.is_some() {
            self.threads[thread_index].wanted_model = leader_model.clone();
        }
        self.threads[thread_index].title = short_title(&task);
        let leader_thread_id = self.threads[thread_index].id.clone();
        let leader = Member {
            name: "Leader".into(),
            role: "Leader".into(),
            thread_id: leader_thread_id.clone(),
            agent_id: self.pool.agent(agent_index).spec.id.clone(),
            model: leader_model,
            hue: hue_for_member(0),
            leader: true,
            removed: false,
        };
        let mut team = Team::new(format!("team-{leader_thread_id}"), leader, task.trim(), growth, max_size.clamp(1, MAX_SIZE_CAP));
        team.note(&format!("Team started: {}", team.task.clone()), now());
        self.teams.push(team);
        let team_index = self.teams.len() - 1;
        let mut failures = Vec::new();
        for spec in members.into_iter().filter(|spec| !spec.name.trim().is_empty() || !spec.role.trim().is_empty()) {
            if let Err(failure) = self.team_start_member(team_index, spec) {
                failures.push(failure);
            }
        }
        let first_prompt = prompt::leader_prompt(&self.teams[team_index]);
        self.submit(thread_index, first_prompt);
        self.save_team(team_index);
        self.save();
        json!({ "teamId": self.teams[team_index].id, "threadId": leader_thread_id, "failures": failures })
    }

    /// Starts one member as a worker of the leader thread and posts its join. Err says why it could not start.
    pub(crate) fn team_start_member(&mut self, team_index: usize, spec: MemberSpec) -> Result<String, String> {
        let team = &self.teams[team_index];
        if !team.has_room_for_one_more() {
            return Err(format!("the team is full ({} members)", team.max_size));
        }
        let leader_thread_id = team.leader_thread_id.clone();
        let name = team.free_name(if spec.name.trim().is_empty() { &spec.role } else { &spec.name });
        let worker_prompt = prompt::helper_prompt(team, &name, &spec);
        let cwd = self.thread(&leader_thread_id).map(|thread| thread.cwd.clone());
        let agent_id = spec.agent_id.clone().filter(|id| !id.is_empty()).unwrap_or_else(|| "auto".into());
        let started = self.start_task(agent_id, worker_prompt, cwd, spec.model.clone(), Vec::new(), None, Some(leader_thread_id));
        let Some(thread_id) = started.get("threadId").and_then(Value::as_str).map(String::from) else {
            let failure = started.get("error").and_then(Value::as_str).unwrap_or("could not start").to_string();
            self.teams[team_index].note(&format!("{name} could not start: {failure}"), now());
            return Err(failure);
        };
        let agent = started.get("agent").and_then(Value::as_str).unwrap_or_default().to_string();
        let name = self.teams[team_index].add_member(&name, &spec.role, thread_id.clone(), agent, spec.model.clone())?;
        let role = self.teams[team_index].member_by_name(&name).map(|member| member.role.clone()).unwrap_or_default();
        if let Some(thread_index) = self.thread_index_of(&thread_id) {
            self.threads[thread_index].title = format!("{name} · {role}");
        }
        let join_text = if spec.task.trim().is_empty() { format!("{name} joined as {role}.") } else { format!("{name} joined as {role}: {}", spec.task.trim()) };
        self.teams[team_index].push(RoomPost { id: 0, from: name.clone(), text: join_text, mentions: Vec::new(), at: now(), kind: PostKind::Join });
        agent::sounds::play(agent::sounds::Sound::PanelOpen);
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn titles_are_short_and_marked() {
        assert_eq!(super::short_title("Fix login\nmore"), "Team · Fix login");
        assert!(super::short_title(&"x".repeat(80)).ends_with('…'));
    }
}
