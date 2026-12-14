//! Open races saved in `~/.mirai/races.json`, so the Race results drawer comes back after a restart
//! and the startup cleanup leaves their worktrees alone.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct SavedCandidate {
    pub(crate) number: usize,
    pub(crate) agent_id: String,
    pub(crate) agent_name: String,
    pub(crate) model: String,
    pub(crate) thread_id: Option<String>,
    pub(crate) branch: String,
    pub(crate) folder: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct SavedRace {
    pub(crate) id: String,
    pub(crate) project: String,
    pub(crate) base: String,
    pub(crate) prompt: String,
    pub(crate) todo_id: Option<u64>,
    pub(crate) candidates: Vec<SavedCandidate>,
}

fn store_path() -> PathBuf {
    paths::mirai_dir().join("races.json")
}

fn load_from(path: &Path) -> Vec<SavedRace> {
    paths::safe_file::read_or_quarantine(path, |text| serde_json::from_str(text).ok()).unwrap_or_default()
}

fn save_to(path: &Path, races: &[SavedRace]) {
    let Ok(text) = serde_json::to_string_pretty(races) else { return };
    if let Err(error) = paths::safe_file::atomic_write(path, text.as_bytes()) {
        eprintln!("could not save {}: {error}", path.display());
    }
}

fn with_race(mut races: Vec<SavedRace>, race: SavedRace) -> Vec<SavedRace> {
    races.retain(|saved| saved.id != race.id);
    races.push(race);
    races
}

pub(crate) fn load() -> Vec<SavedRace> {
    load_from(&store_path())
}

pub(crate) fn upsert(race: SavedRace) {
    let path = store_path();
    save_to(&path, &with_race(load_from(&path), race));
}

pub(crate) fn remove(race_id: &str) {
    let path = store_path();
    let mut races = load_from(&path);
    races.retain(|saved| saved.id != race_id);
    save_to(&path, &races);
}

#[cfg(test)]
mod tests {
    use super::{SavedCandidate, SavedRace, load_from, save_to, with_race};

    fn race(id: &str) -> SavedRace {
        let candidate = SavedCandidate { number: 1, agent_id: "codex".into(), agent_name: "Codex".into(), model: String::new(), thread_id: Some("t1".into()), branch: format!("mirai/race-{id}-1"), folder: "C:/p/.mirai-worktrees/race-1".into() };
        SavedRace { id: id.into(), project: "C:/p".into(), base: "abc".into(), prompt: "Fix it".into(), todo_id: Some(4), candidates: vec![candidate] }
    }

    #[test]
    fn a_saved_race_comes_back_and_the_same_id_replaces_it() {
        let path = std::env::temp_dir().join(format!("mirai-races-{}.json", git_panel::race_git::new_race_id()));
        assert!(load_from(&path).is_empty());
        save_to(&path, &with_race(Vec::new(), race("aa")));
        let mut changed = race("aa");
        changed.prompt = "Other".into();
        save_to(&path, &with_race(load_from(&path), changed));
        save_to(&path, &with_race(load_from(&path), race("bb")));
        let loaded = load_from(&path);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].prompt, "Other");
        assert_eq!(loaded[1], race("bb"));
        let _ = std::fs::remove_file(path);
    }
}
