//! The conflict guard: the first running member to edit a file holds it for its turn. A second member that edits
//! the same file is paused on it (told to leave it), and the room shows an amber row; when the holder's turn ends
//! the file is released, the waiting member is told to go on, and the room shows a green row.

use team::{FileClaim, PostKind, RoomPost};

use super::now;
use crate::Hub;

/// "F:\\app\\src\\auth\\session.ts" in "F:\\app" -> "src/auth/session.ts".
pub(crate) fn short_path(path: &str, cwd: &str) -> String {
    let cwd = cwd.trim_end_matches(['\\', '/']);
    let relative = if !cwd.is_empty() && path.len() > cwd.len() && path[..cwd.len()].eq_ignore_ascii_case(cwd) { &path[cwd.len()..] } else { path };
    relative.trim_start_matches(['\\', '/']).replace('\\', "/")
}

impl Hub {
    /// Every half second: new edits make claims; a second editor on a claimed file is paused.
    pub(crate) fn check_team_conflicts(&mut self) {
        for team_index in 0..self.teams.len() {
            self.drop_idle_waiters(team_index);
            self.release_idle_holders(team_index);
            let members: Vec<(String, String)> = self.teams[team_index].active_members().map(|member| (member.name.clone(), member.thread_id.clone())).collect();
            for (name, thread_id) in members {
                let Some(thread) = self.thread(&thread_id).filter(|thread| thread.is_busy()) else { continue };
                let (edited, cwd) = (thread.turn_edited.clone(), thread.cwd.clone());
                for file in edited {
                    self.claim_or_pause(team_index, &name, &thread_id, &file, &cwd);
                }
            }
        }
    }

    fn claim_or_pause(&mut self, team_index: usize, name: &str, thread_id: &str, file: &str, cwd: &str) {
        let team = &mut self.teams[team_index];
        let Some(claim) = team.claims.iter_mut().find(|claim| claim.file.eq_ignore_ascii_case(file)) else {
            team.claims.push(FileClaim { file: file.to_string(), holder: name.to_string(), waiting: Vec::new() });
            return;
        };
        if claim.holder == name || claim.waiting.iter().any(|waiting| waiting == name) {
            return;
        }
        claim.waiting.push(name.to_string());
        let holder = claim.holder.clone();
        let shown = short_path(file, cwd);
        let leader = team.leader().map(|member| member.name.clone()).unwrap_or_default();
        let text = format!("{holder} and {name} both edit {shown}");
        let mut post = RoomPost::new(team::MIRAI, text, PostKind::Conflict { file: shown.clone(), holder: holder.clone(), waiting: name.to_string() }, now());
        if !leader.is_empty() {
            post.mentions = vec![leader];
        }
        let post_id = team.push(post);
        agent::sounds::play(agent::sounds::Sound::ApprovalNeeded);
        self.send_team_message(
            thread_id.to_string(),
            format!("Paused on {shown}: {holder} is editing it right now. Don't change {shown} again until you are told it is released; go on with other work meanwhile. If you already changed it, say so in the room."),
        );
        self.route_post(team_index, post_id, false);
        self.save_team(team_index);
    }

    fn member_is_busy(&self, team_index: usize, name: &str) -> bool {
        let thread_id = self.teams[team_index].member_by_name(name).map(|member| member.thread_id.clone());
        thread_id.and_then(|thread_id| self.thread(&thread_id).map(|thread| thread.is_busy())).unwrap_or(false)
    }

    /// A paused member whose turn ended gave up on the file: it is no longer waiting, so a later release won't wake it.
    fn drop_idle_waiters(&mut self, team_index: usize) {
        let waiters: Vec<String> = self.teams[team_index].claims.iter().flat_map(|claim| claim.waiting.iter().cloned()).collect();
        let idle: Vec<String> = waiters.into_iter().filter(|name| !self.member_is_busy(team_index, name)).collect();
        if idle.is_empty() {
            return;
        }
        for claim in self.teams[team_index].claims.iter_mut() {
            claim.waiting.retain(|waiting| !idle.contains(waiting));
        }
    }

    /// A holder whose turn ended (or stopped) without the turn-end hook gives its files back.
    fn release_idle_holders(&mut self, team_index: usize) {
        let holders: Vec<String> = self.teams[team_index].claims.iter().map(|claim| claim.holder.clone()).collect();
        let idle: Vec<String> = holders.into_iter().filter(|holder| !self.member_is_busy(team_index, holder)).collect();
        for holder in idle {
            self.release_team_claims(team_index, &holder);
        }
    }

    /// The member's turn ended: its files are released and members still waiting on them (still running) go on.
    pub(crate) fn release_team_claims(&mut self, team_index: usize, member: &str) {
        let holder_thread = self.teams[team_index].member_by_name(member).map(|holder| holder.thread_id.clone());
        let cwd = holder_thread.and_then(|thread_id| self.thread(&thread_id).map(|thread| thread.cwd.clone())).unwrap_or_default();
        let team = &mut self.teams[team_index];
        for claim in team.claims.iter_mut() {
            claim.waiting.retain(|waiting| waiting != member);
        }
        let (held, kept): (Vec<FileClaim>, Vec<FileClaim>) = std::mem::take(&mut team.claims).into_iter().partition(|claim| claim.holder == member);
        team.claims = kept;
        let mut posted = false;
        for claim in held {
            let shown = short_path(&claim.file, &cwd);
            let still_waiting: Vec<String> = claim.waiting.into_iter().filter(|waiting| self.member_is_busy(team_index, waiting)).collect();
            for waiting in still_waiting {
                let text = format!("{member} released {shown}");
                self.teams[team_index].push(RoomPost::new(team::MIRAI, text, PostKind::Released { file: shown.clone(), holder: member.to_string(), waiting: waiting.clone() }, now()));
                posted = true;
                if let Some(thread_id) = self.teams[team_index].member_by_name(&waiting).map(|entry| entry.thread_id.clone()) {
                    self.send_team_message(thread_id, format!("{member} released {shown}. You may edit it now: read it first and build on top of {member}'s change."));
                }
            }
        }
        if posted {
            self.save_team(team_index);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn paths_are_shown_relative_with_slashes() {
        assert_eq!(super::short_path("F:\\app\\src\\auth\\session.ts", "F:\\app"), "src/auth/session.ts");
        assert_eq!(super::short_path("F:\\other\\a.ts", "F:\\app"), "F:/other/a.ts");
    }
}
