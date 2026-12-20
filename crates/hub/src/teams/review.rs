//! A reviewer's verdict on one file: findings ("changes asked") wake the leader, who sends them to the author;
//! a verdict with nothing to fix closes the loop with an "approved" event row.

use serde_json::{Value, json};
use team::{Finding, PostKind, RoomPost, Severity};

use super::now;
use crate::Hub;
use crate::calls::error;

fn has_work(findings: &[Finding]) -> bool {
    findings.iter().any(|finding| finding.severity != Severity::LooksGood)
}

impl Hub {
    pub(crate) fn team_review(&mut self, caller_thread: String, file: String, text: String, findings: Vec<Finding>) -> Value {
        let Some(team_index) = self.team_index_of_thread(&caller_thread) else { return error("not in a team: team_review works only from a team thread") };
        let Some(reviewer) = self.teams[team_index].member_by_thread(&caller_thread).filter(|member| !member.removed).cloned() else {
            return error("this thread is not a member of that team");
        };
        let file = file.trim().to_string();
        if file.is_empty() {
            return error("file is required");
        }
        let findings: Vec<Finding> = findings.into_iter().filter(|finding| !finding.text.trim().is_empty()).collect();
        let team = &self.teams[team_index];
        let round = team.review_rounds(&file) + 1;
        let leader = team.leader().map(|member| member.name.clone()).unwrap_or_default();
        let approved = !has_work(&findings);
        let (kind, text) = if approved {
            let fixed = team.open_findings(&file);
            (PostKind::Approved { file: file.clone(), fixed, round }, format!("{} approved {file}", reviewer.name))
        } else {
            let text = if text.trim().is_empty() { format!("Changes asked on {file}.") } else { text.trim().to_string() };
            (PostKind::Review { file: file.clone(), findings, round }, text)
        };
        let mut post = RoomPost::new(reviewer.name.clone(), text, kind, now());
        if !leader.is_empty() && reviewer.name != leader {
            post.mentions = vec![leader];
        }
        let post_id = self.teams[team_index].push(post);
        self.route_post(team_index, post_id, true);
        self.save_team(team_index);
        json!({ "postId": post_id, "approved": approved, "round": round })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_must_and_should_findings_keep_a_file_open() {
        let ok = Finding { severity: Severity::LooksGood, text: "fine".into(), at: String::new() };
        let must = Finding { severity: Severity::MustFix, text: "bad".into(), at: String::new() };
        assert!(!has_work(&[ok.clone()]));
        assert!(has_work(&[ok, must]));
    }
}
