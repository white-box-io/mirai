//! Putting a restore point's files back: all of them, or only the picked ones.

use anyhow::{Context as _, Result, bail};
use std::path::Path;

use super::copy::copy_file;
use super::git::write_from_git;
use super::undo::save_undo;
use super::{Point, RestorePlan, load_point, lock_work, plan_point};

/// The files a restore touched, relative to the folder the snapshot was taken in.
#[derive(Debug, PartialEq, Eq)]
pub struct RestoreDone {
    pub rewritten: Vec<String>,
    pub removed: Vec<String>,
}

impl RestoreDone {
    pub fn count(&self) -> usize {
        self.rewritten.len() + self.removed.len()
    }
}

/// The part of `plan` named by `paths`. A path that is not in the plan refuses the whole pick.
fn pick_from_plan(plan: &RestorePlan, paths: &[String]) -> Result<RestorePlan> {
    let wanted: Vec<String> = paths.iter().map(|path| path.replace('\\', "/")).collect();
    if let Some(unknown) = wanted.iter().find(|path| !plan.changed.contains(path) && !plan.removed.contains(path)) {
        bail!("{unknown} is not part of this restore");
    }
    let picked = |list: &[String]| list.iter().filter(|path| wanted.contains(path)).cloned().collect();
    Ok(RestorePlan { changed: picked(&plan.changed), removed: picked(&plan.removed) })
}

pub(super) fn remove_file_if_there(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if path.is_file() => Err(error).with_context(|| format!("could not remove {}", path.display())),
        _ => Ok(()),
    }
}

/// Saves the undo point first: when that fails nothing is changed.
fn apply(point: &Point, thread_id: &str, turn: usize, plan: RestorePlan) -> Result<RestoreDone> {
    if plan.is_empty() {
        return Ok(RestoreDone { rewritten: Vec::new(), removed: Vec::new() });
    }
    let touched: Vec<&str> = plan.changed.iter().chain(&plan.removed).map(String::as_str).collect();
    save_undo(thread_id, &point.folder, &touched).context("could not save an undo point, nothing was changed")?;
    for relative in &plan.removed {
        remove_file_if_there(&point.folder.join(relative))?;
    }
    match &point.copy {
        Some(saved_root) => {
            for relative in &plan.changed {
                copy_file(saved_root, &point.folder, relative)?;
            }
        }
        None => write_from_git(&point.folder, thread_id, turn, &plan.changed)?,
    }
    Ok(RestoreDone { rewritten: plan.changed, removed: plan.removed })
}

/// Puts back only `paths`, each of which must be in `plan_restore`. Blocking.
pub fn restore_files(thread_id: &str, turn: usize, paths: &[String]) -> Result<RestoreDone> {
    let _guard = lock_work();
    let point = load_point(thread_id, turn)?;
    let picked = pick_from_plan(&plan_point(&point, thread_id, turn)?, paths)?;
    apply(&point, thread_id, turn, picked)
}

/// Puts all files of the restore point back. Blocking. Returns how many files were rewritten or removed.
pub fn restore(thread_id: &str, turn: usize) -> Result<usize> {
    let _guard = lock_work();
    let point = load_point(thread_id, turn)?;
    let plan = plan_point(&point, thread_id, turn)?;
    apply(&point, thread_id, turn, plan).map(|done| done.count())
}

#[cfg(test)]
mod tests {
    use super::{RestorePlan, pick_from_plan};

    #[test]
    fn only_paths_of_the_plan_can_be_picked() {
        let plan = RestorePlan { changed: vec!["a.txt".into(), "src/b.rs".into()], removed: vec!["c.txt".into()] };
        let picked = pick_from_plan(&plan, &["src\\b.rs".to_string(), "c.txt".to_string()]).unwrap();
        assert_eq!(picked.changed, ["src/b.rs"]);
        assert_eq!(picked.removed, ["c.txt"]);
        assert!(pick_from_plan(&plan, &["a.txt".to_string(), "../a.txt".to_string()]).is_err());
        assert!(pick_from_plan(&plan, &[]).unwrap().is_empty());
    }
}
