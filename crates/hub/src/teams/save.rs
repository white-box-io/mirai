//! One file per team, `~/.mirai/teams/<team-id>.json`, written atomically off the hub loop.
//! A busy room rewrites only its own file, and an older snapshot never overwrites a newer one.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use team::Team;

fn teams_dir() -> PathBuf {
    paths::mirai_dir().join("teams")
}

fn team_file(team_id: &str) -> PathBuf {
    let safe: String = team_id.chars().map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '_' }).collect();
    teams_dir().join(format!("{safe}.json"))
}

pub(crate) fn load_all() -> Vec<Team> {
    let Ok(entries) = std::fs::read_dir(teams_dir()) else { return Vec::new() };
    let mut teams: Vec<Team> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .filter_map(|path| paths::safe_file::read_or_quarantine(&path, |text| serde_json::from_str::<Team>(text).ok()))
        .collect();
    teams.sort_by(|left, right| left.id.cmp(&right.id));
    teams
}

static NEXT_SNAPSHOT: AtomicU64 = AtomicU64::new(1);
static LAST_WRITTEN: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

pub(crate) fn save_team(team: &Team) {
    let Ok(bytes) = serde_json::to_vec(team) else { return };
    let (team_id, snapshot) = (team.id.clone(), NEXT_SNAPSHOT.fetch_add(1, Ordering::SeqCst));
    std::thread::spawn(move || {
        let mut written = LAST_WRITTEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let last = written.get_or_insert_with(HashMap::new).entry(team_id.clone()).or_insert(0);
        if snapshot > *last {
            if let Err(error) = paths::safe_file::atomic_write(&team_file(&team_id), &bytes) {
                eprintln!("mirai: could not save team {team_id}: {error}");
            }
            *last = snapshot;
        }
    });
}

pub(crate) fn delete_team_file(team_id: &str) {
    let path = team_file(team_id);
    let _ = std::fs::remove_file(path);
}
