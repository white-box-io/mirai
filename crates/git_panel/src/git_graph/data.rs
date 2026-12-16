//! Reads what the Git tab shows: the commits of every branch, remote branch and tag, the refs themselves,
//! stashes and the uncommitted work. Blocking: every function runs on a background thread.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::git_cli::{LineCounts, parse_numstat, run};

const GRAPH_LIMIT: &str = "1500";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    /// The checked out branch (or a detached HEAD, named "HEAD").
    Head,
    Local,
    Remote,
    Tag,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefLabel {
    pub name: String,
    pub kind: RefKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphCommit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub refs: Vec<RefLabel>,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefEntry {
    /// Short name: `main`, `mirai/main`, `v1.2.0`.
    pub name: String,
    pub kind: RefKind,
    pub hash: String,
    pub ahead: u32,
    pub behind: u32,
    /// The upstream branch was deleted on the remote.
    pub gone: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StashEntry {
    pub name: String,
    pub hash: String,
    pub summary: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphData {
    pub top: PathBuf,
    pub commits: Vec<GraphCommit>,
    pub refs: Vec<RefEntry>,
    pub stashes: Vec<StashEntry>,
    pub head: Option<String>,
    /// How many files have uncommitted changes.
    pub changed: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitDetail {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub committer: String,
    pub message: String,
    pub files: Vec<(String, LineCounts)>,
}

/// None when the folder is not inside a git repository.
pub fn read_graph(folder: &Path) -> Option<GraphData> {
    let top = PathBuf::from(run(folder, ["rev-parse", "--show-toplevel"]).ok()?.trim());
    let head = run(&top, ["rev-parse", "--verify", "-q", "HEAD"]).ok().map(|hash| hash.trim().to_string()).filter(|hash| !hash.is_empty());
    // Branches, remote branches and tags only: tools keep checkpoint refs of their own that would flood the graph.
    let mut log = vec!["log", "--branches", "--remotes", "--tags", "--date-order", "--decorate=full", "-n", GRAPH_LIMIT, "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s"];
    if head.is_some() {
        log.push("HEAD");
    }
    let commits = parse_graph_log(&run(&top, log).unwrap_or_default());
    let refs = parse_refs(&run(&top, ["for-each-ref", "--format=%(refname)%1f%(objectname)%1f%(upstream:track,nobracket)%1f%(HEAD)", "refs/heads", "refs/remotes", "refs/tags"]).unwrap_or_default());
    let stashes = parse_stashes(&run(&top, ["stash", "list", "--format=%gd%x1f%H%x1f%s"]).unwrap_or_default());
    let changed = run(&top, ["--no-optional-locks", "status", "--porcelain", "--untracked-files=normal"]).unwrap_or_default().lines().filter(|line| !line.trim().is_empty()).count();
    Some(GraphData { top, commits, refs, stashes, head, changed })
}

pub fn read_detail(top: &Path, hash: &str) -> Option<CommitDetail> {
    let header = run(top, ["show", "--no-patch", "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%B", hash]).ok()?;
    let mut fields = header.splitn(7, '\x1f');
    let hash = fields.next()?.trim().to_string();
    let parents: Vec<String> = fields.next()?.split_whitespace().map(String::from).collect();
    let author = fields.next()?.to_string();
    let email = fields.next()?.to_string();
    let time = fields.next()?.trim().parse().unwrap_or(0);
    let committer = fields.next()?.to_string();
    let message = fields.next().unwrap_or_default().trim().to_string();
    // A merge shows what it brought in over its first parent; `git show` alone gives a merge no file list.
    let first_parent = format!("{hash}^1");
    let numstat = if parents.len() > 1 {
        run(top, ["diff", "--numstat", "-z", "--no-renames", first_parent.as_str(), hash.as_str()])
    } else {
        run(top, ["show", "--numstat", "-z", "--no-renames", "--format=", hash.as_str()])
    };
    let files = parse_numstat(&numstat.unwrap_or_default());
    Some(CommitDetail { hash, parents, author, email, time, committer, message, files })
}

pub fn parse_graph_log(output: &str) -> Vec<GraphCommit> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(7, '\x1f');
            let hash = fields.next()?.trim().to_string();
            if hash.is_empty() {
                return None;
            }
            Some(GraphCommit {
                hash,
                parents: fields.next()?.split_whitespace().map(String::from).collect(),
                author: fields.next()?.to_string(),
                email: fields.next()?.to_string(),
                time: fields.next()?.trim().parse().unwrap_or(0),
                refs: parse_decoration(fields.next()?),
                summary: fields.next().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// `%D` with `--decorate=full`: `HEAD -> refs/heads/main, refs/remotes/origin/main, tag: refs/tags/v1`.
pub fn parse_decoration(text: &str) -> Vec<RefLabel> {
    let mut labels = Vec::new();
    for item in text.split(", ").map(str::trim).filter(|item| !item.is_empty()) {
        if let Some(branch) = item.strip_prefix("HEAD -> ") {
            if let Some(name) = branch.strip_prefix("refs/heads/") {
                labels.push(RefLabel { name: name.to_string(), kind: RefKind::Head });
            }
        } else if item == "HEAD" {
            labels.push(RefLabel { name: "HEAD".to_string(), kind: RefKind::Head });
        } else if let Some(tag) = item.strip_prefix("tag: ") {
            labels.push(RefLabel { name: tag.strip_prefix("refs/tags/").unwrap_or(tag).to_string(), kind: RefKind::Tag });
        } else if let Some(name) = item.strip_prefix("refs/heads/") {
            labels.push(RefLabel { name: name.to_string(), kind: RefKind::Local });
        } else if let Some(name) = item.strip_prefix("refs/remotes/") {
            if !name.ends_with("/HEAD") {
                labels.push(RefLabel { name: name.to_string(), kind: RefKind::Remote });
            }
        }
    }
    labels
}

/// `git for-each-ref` lines: refname, object, upstream track (`ahead 2, behind 1` or `gone`), HEAD marker.
pub fn parse_refs(output: &str) -> Vec<RefEntry> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\x1f');
            let refname = fields.next()?.trim();
            let hash = fields.next()?.trim().to_string();
            let track = fields.next().unwrap_or_default().trim();
            let current = fields.next().unwrap_or_default().trim() == "*";
            let (name, kind) = if let Some(name) = refname.strip_prefix("refs/heads/") {
                (name, if current { RefKind::Head } else { RefKind::Local })
            } else if let Some(name) = refname.strip_prefix("refs/remotes/") {
                if name.ends_with("/HEAD") {
                    return None;
                }
                (name, RefKind::Remote)
            } else {
                (refname.strip_prefix("refs/tags/")?, RefKind::Tag)
            };
            let (ahead, behind, gone) = parse_track(track);
            Some(RefEntry { name: name.to_string(), kind, hash, ahead, behind, gone })
        })
        .collect()
}

fn parse_track(track: &str) -> (u32, u32, bool) {
    let mut ahead = 0;
    let mut behind = 0;
    for part in track.split(',').map(str::trim) {
        if let Some(count) = part.strip_prefix("ahead ") {
            ahead = count.parse().unwrap_or(0);
        } else if let Some(count) = part.strip_prefix("behind ") {
            behind = count.parse().unwrap_or(0);
        }
    }
    (ahead, behind, track == "gone")
}

pub fn parse_stashes(output: &str) -> Vec<StashEntry> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\x1f');
            let name = fields.next()?.trim().to_string();
            let hash = fields.next()?.trim().to_string();
            let summary = fields.next().unwrap_or_default().to_string();
            (!name.is_empty()).then_some(StashEntry { name, hash, summary })
        })
        .collect()
}

pub fn now_seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// A short age for the commit list: `now`, `5m`, `3h`, `2d`, `3w`, `4mo`, `2y`.
pub fn short_age(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (minute, hour, day) = (60, 3_600, 86_400);
    match seconds {
        s if s < minute => "now".to_string(),
        s if s < hour => format!("{}m", s / minute),
        s if s < day => format!("{}h", s / hour),
        s if s < day * 7 => format!("{}d", s / day),
        s if s < day * 30 => format!("{}w", s / (day * 7)),
        s if s < day * 365 => format!("{}mo", s / (day * 30)),
        s => format!("{}y", s / (day * 365)),
    }
}

/// A longer age for the details pane: `5 minutes ago`, `3 days ago`.
pub fn long_age(seconds: i64) -> String {
    let short = short_age(seconds);
    if short == "now" {
        return "just now".to_string();
    }
    let split = short.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(short.len());
    let (count, unit) = short.split_at(split);
    let count: i64 = count.parse().unwrap_or(0);
    let unit = match unit {
        "m" => "minute",
        "h" => "hour",
        "d" => "day",
        "w" => "week",
        "mo" => "month",
        _ => "year",
    };
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

/// Up to two capital letters from a name: `Akash Debnath` -> `AD`, `orca` -> `O`.
pub fn initials(name: &str) -> String {
    let letters: String = name.split_whitespace().filter_map(|word| word.chars().find(|letter| letter.is_alphanumeric())).take(2).flat_map(char::to_uppercase).collect();
    if letters.is_empty() { "?".to_string() } else { letters }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn log_reads_parents_refs_and_summary() {
        let output = "aaa\x1fbbb ccc\x1fAda\x1fada@x.io\x1f1700000000\x1fHEAD -> refs/heads/main, refs/remotes/mirai/main, tag: refs/tags/v1\x1fMerge: things\nbbb\x1f\x1fLin\x1flin@x.io\x1f1690000000\x1f\x1fFirst";
        let commits = parse_graph_log(output);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].parents, vec!["bbb".to_string(), "ccc".to_string()]);
        assert_eq!(commits[0].summary, "Merge: things");
        assert_eq!(
            commits[0].refs,
            vec![
                RefLabel { name: "main".into(), kind: RefKind::Head },
                RefLabel { name: "mirai/main".into(), kind: RefKind::Remote },
                RefLabel { name: "v1".into(), kind: RefKind::Tag },
            ]
        );
        assert!(commits[1].parents.is_empty());
        assert!(commits[1].refs.is_empty());
        assert_eq!(commits[1].time, 1690000000);
    }

    #[::core::prelude::v1::test]
    fn decoration_skips_remote_head_and_other_refs() {
        let labels = parse_decoration("refs/remotes/origin/HEAD, refs/orca/checkpoints/x, refs/heads/feature/a, HEAD");
        assert_eq!(labels, vec![RefLabel { name: "feature/a".into(), kind: RefKind::Local }, RefLabel { name: "HEAD".into(), kind: RefKind::Head }]);
    }

    #[::core::prelude::v1::test]
    fn refs_read_kinds_and_tracking() {
        let output = "refs/heads/main\x1faaa\x1fahead 2, behind 3\x1f*\nrefs/heads/old\x1fbbb\x1fgone\x1f \nrefs/remotes/mirai/HEAD\x1faaa\x1f\x1f \nrefs/remotes/mirai/main\x1faaa\x1f\x1f \nrefs/tags/v1.0\x1fccc\x1f\x1f \n";
        let refs = parse_refs(output);
        assert_eq!(refs.len(), 4);
        assert_eq!((refs[0].kind, refs[0].ahead, refs[0].behind), (RefKind::Head, 2, 3));
        assert!(refs[1].gone);
        assert_eq!((refs[2].name.as_str(), refs[2].kind), ("mirai/main", RefKind::Remote));
        assert_eq!((refs[3].name.as_str(), refs[3].kind), ("v1.0", RefKind::Tag));
    }

    #[::core::prelude::v1::test]
    fn stashes_split_fields() {
        let stashes = parse_stashes("stash@{0}\x1fabc\x1fWIP on main: work\n");
        assert_eq!(stashes, vec![StashEntry { name: "stash@{0}".into(), hash: "abc".into(), summary: "WIP on main: work".into() }]);
    }

    #[::core::prelude::v1::test]
    fn ages_read_well() {
        assert_eq!(short_age(30), "now");
        assert_eq!(short_age(5 * 60), "5m");
        assert_eq!(short_age(3 * 86_400), "3d");
        assert_eq!(long_age(3_600), "1 hour ago");
        assert_eq!(long_age(2 * 86_400 * 30), "2 months ago");
    }

    #[::core::prelude::v1::test]
    fn initials_take_two_words() {
        assert_eq!(initials("Akash Debnath"), "AD");
        assert_eq!(initials("orca"), "O");
        assert_eq!(initials(""), "?");
    }
}
