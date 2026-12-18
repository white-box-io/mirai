//! GitHub pull request checks and review feedback, read with the `gh` CLI. Blocking: call off the hub thread.

use std::path::Path;
use std::process::{Command, Stdio};
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn gh_command() -> Command {
    let mut command = Command::new("gh");
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn gh_ready() -> Result<(), String> {
    match gh_command().args(["auth", "status"]).output() {
        Err(_) => Err("Install the GitHub CLI (gh) to watch pull requests".to_string()),
        Ok(output) if output.status.success() => Ok(()),
        Ok(_) => Err("Run `gh auth login` to watch pull requests".to_string()),
    }
}

const PROMPT_LIMIT: usize = 12_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckSummary { pub name: String, pub run_id: Option<String>, pub state: String }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrStatus {
    pub number: u64, pub url: String, pub state: String, pub branch: String,
    pub review_decision: Option<String>, pub passed: Vec<CheckSummary>, pub failed: Vec<CheckSummary>, pub pending: Vec<CheckSummary>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewComment { pub path: String, pub line: Option<u64>, pub body: String, pub author: String, pub outdated: bool }

pub fn parse_pr_status(json: &str) -> Result<Option<PrStatus>, String> {
    let value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if value.is_null() { return Ok(None); }
    let rollup = value["statusCheckRollup"].as_array().cloned().unwrap_or_default();
    let mut status = PrStatus { number: value["number"].as_u64().unwrap_or_default(), url: str_field(&value,"url"), state: str_field(&value,"state"), branch: str_field(&value,"headRefName"), review_decision: value["reviewDecision"].as_str().map(str::to_string), passed: vec![], failed: vec![], pending: vec![] };
    for item in rollup {
        let name = item["name"].as_str().or(item["context"].as_str()).unwrap_or("check").to_string();
        let conclusion = item["conclusion"].as_str().unwrap_or("").to_ascii_uppercase();
        let state = item["status"].as_str().unwrap_or("").to_ascii_uppercase();
        let run_id = item["databaseId"].as_u64().or_else(|| item["workflowRun"].as_object().and_then(|v|v.get("databaseId")).and_then(Value::as_u64)).map(|n|n.to_string());
        let check = CheckSummary { name, run_id, state: if !conclusion.is_empty() {conclusion.clone()} else {state.clone()} };
        if matches!(conclusion.as_str(), "SUCCESS"|"NEUTRAL"|"SKIPPED") { status.passed.push(check); }
        else if matches!(conclusion.as_str(), "FAILURE"|"TIMED_OUT"|"ACTION_REQUIRED"|"CANCELLED"|"STARTUP_FAILURE") { status.failed.push(check); }
        else { status.pending.push(check); }
    }
    Ok(Some(status))
}
fn str_field(v: &Value, key: &str) -> String { v[key].as_str().unwrap_or_default().to_string() }

pub fn pr_for_branch(top: &Path) -> Result<Option<PrStatus>, String> {
    gh_ready()?;
    let out = gh_command().current_dir(top).args(["pr","view","--json","number,url,state,headRefName,reviewDecision,statusCheckRollup"]).output().map_err(|e|e.to_string())?;
    if !out.status.success() { return Err(String::from_utf8_lossy(&out.stderr).trim().to_string()); }
    parse_pr_status(&String::from_utf8_lossy(&out.stdout))
}

pub fn failed_check_logs(top: &Path, run_id: &str) -> Result<String, String> {
    gh_ready()?;
    let out = gh_command().current_dir(top).args(["run","view",run_id,"--log-failed"]).output().map_err(|e|e.to_string())?;
    if !out.status.success() { return Err(String::from_utf8_lossy(&out.stderr).trim().to_string()); }
    Ok(limit_job_logs(&strip_ansi(&String::from_utf8_lossy(&out.stdout)), 200))
}
fn strip_ansi(input: &str) -> String {
    let mut out=String::new(); let mut chars=input.chars().peekable();
    while let Some(ch)=chars.next() { if ch=='\x1b' { if chars.peek()==Some(&'[') { chars.next(); for c in chars.by_ref() { if ('@'..='~').contains(&c) {break;} } } } else {out.push(ch);} } out
}
fn limit_job_logs(text: &str, max: usize) -> String {
    let mut jobs: Vec<(String, Vec<&str>)> = Vec::new();
    for line in text.lines() { if line.starts_with("##[group]") || (line.ends_with("\t") && line.contains('\t')) { jobs.push((line.trim_matches('\t').trim_start_matches("##[group]").to_string(),Vec::new())); }
        if jobs.is_empty() { jobs.push(("Failed checks".into(),Vec::new())); }
        jobs.last_mut().unwrap().1.push(line);
    }
    jobs.into_iter().map(|(name,lines)|format!("{name}\n{}",lines.into_iter().rev().take(max).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"))).collect::<Vec<_>>().join("\n\n")
}

pub fn parse_review_comments(comments_json: &str, reviews_json: &str, include_outdated: bool) -> Result<Vec<ReviewComment>, String> {
    let comments: Value=serde_json::from_str(comments_json).map_err(|e|e.to_string())?;
    let reviews: Value=serde_json::from_str(reviews_json).map_err(|e|e.to_string())?;
    let mut out=Vec::new();
    if let Some(items)=comments.as_array() { for item in items { let outdated=item["position"].is_null() || item["original_line"].as_u64().is_some() && item["line"].is_null(); if outdated && !include_outdated {continue;}
        out.push(ReviewComment {path:str_field(item,"path"),line:item["line"].as_u64().or(item["original_line"].as_u64()),body:str_field(item,"body"),author:item["user"]["login"].as_str().unwrap_or("").into(),outdated}); } }
    if let Some(items)=reviews.as_array() { for item in items { if item["body"].as_str().unwrap_or("").trim().is_empty(){continue;} out.push(ReviewComment {path:"(review)".into(),line:None,body:str_field(item,"body"),author:item["user"]["login"].as_str().unwrap_or("").into(),outdated:false}); } }
    Ok(out)
}
pub fn review_comments(top: &Path, number: u64) -> Result<Vec<ReviewComment>, String> {
    gh_ready()?;
    let repo=gh_command().current_dir(top).args(["repo","view","--json","nameWithOwner","-q",".nameWithOwner"]).output().map_err(|e|e.to_string())?;
    if !repo.status.success(){return Err(String::from_utf8_lossy(&repo.stderr).trim().into());}
    let slug=String::from_utf8_lossy(&repo.stdout).trim().to_string();
    let comments=gh_command().current_dir(top).args(["api",&format!("repos/{slug}/pulls/{number}/comments")]).output().map_err(|e|e.to_string())?;
    if !comments.status.success(){return Err(String::from_utf8_lossy(&comments.stderr).trim().into());}
    let reviews=gh_command().current_dir(top).args(["api",&format!("repos/{slug}/pulls/{number}/reviews")]).output().map_err(|e|e.to_string())?;
    if !reviews.status.success(){return Err(String::from_utf8_lossy(&reviews.stderr).trim().into());}
    parse_review_comments(&String::from_utf8_lossy(&comments.stdout),&String::from_utf8_lossy(&reviews.stdout),false)
}

pub fn fix_prompt(failures: &[(String,String)], comments: &[ReviewComment]) -> String {
    let mut text=String::from("Please fix the following pull request checks and review feedback.\n");
    for (name,log) in failures { text.push_str(&format!("\nCheck: {name}\n{log}\n")); }
    for comment in comments { text.push_str(&format!("\n{}:{} ({})\n{}\n",comment.path,comment.line.map(|n|n.to_string()).unwrap_or_else(||"review".into()),comment.author,comment.body)); }
    if text.len()>PROMPT_LIMIT { let mut end=PROMPT_LIMIT; while !text.is_char_boundary(end){end-=1;} text.truncate(end); }
    text
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn rollup_groups_checks() { let p=parse_pr_status(r#"{"number":4,"url":"u","state":"OPEN","headRefName":"b","statusCheckRollup":[{"name":"x","status":"COMPLETED","conclusion":"SUCCESS","databaseId":12},{"name":"y","status":"COMPLETED","conclusion":"FAILURE"},{"name":"z","status":"IN_PROGRESS"}]}"#).unwrap().unwrap(); assert_eq!(p.passed[0].run_id.as_deref(),Some("12")); assert_eq!(p.failed.len(),1); assert_eq!(p.pending.len(),1); }
    #[test] fn comments_skip_outdated_and_group_prompt_by_file() { let c=parse_review_comments(r#"[{"path":"a.rs","line":2,"position":null,"body":"old","user":{"login":"x"}},{"path":"b.rs","line":4,"position":1,"body":"fix","user":{"login":"y"}}]"#,"[]",false).unwrap(); assert_eq!(c.len(),1); let p=fix_prompt(&[("CI".into(),"bad".into())],&c); assert!(p.find("Check: CI").unwrap()<p.find("b.rs:4").unwrap()); }
    #[test] fn prompt_caps_at_limit() { assert_eq!(fix_prompt(&[("x".into(),"z".repeat(20_000))],&[]).len(),PROMPT_LIMIT); }
    #[test] fn logs_keep_last_lines() { let s=limit_job_logs(&(0..250).map(|n|n.to_string()).collect::<Vec<_>>().join("\n"),200); assert!(s.contains("249")); assert!(!s.contains("\n0\n")); }
}
