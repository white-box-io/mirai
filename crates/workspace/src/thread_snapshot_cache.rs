//! Keeps the big lists of the open thread (models, plan) behind an `Arc`, so a frame that sees the same
//! list again shares it instead of copying it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use super::ThreadSnapshot;

#[derive(Default)]
struct SharedLists {
    models: HashMap<String, Arc<Vec<(String, String)>>>,
    plans: HashMap<String, Arc<Vec<(String, String)>>>,
}

thread_local! {
    static SHARED: RefCell<SharedLists> = RefCell::new(SharedLists::default());
    static SNAPSHOT: RefCell<Option<(SnapshotKey, Rc<ThreadSnapshot>)>> = const { RefCell::new(None) };
}

/// Everything that decides what a snapshot holds: hub revision, thread, changes view, and the
/// time/pool values that move on their own.
#[derive(PartialEq)]
pub(crate) struct SnapshotKey {
    pub(crate) hub_revision: u64,
    pub(crate) thread_id: String,
    pub(crate) show_changes: bool,
    pub(crate) running_seconds: Option<u64>,
    pub(crate) needs_sign_in: bool,
    pub(crate) running_workers: usize,
}

/// The last snapshot, when it was built for the same key.
pub(crate) fn cached_snapshot(key: &SnapshotKey) -> Option<Rc<ThreadSnapshot>> {
    SNAPSHOT.with(|slot| {
        let slot = slot.borrow();
        match &*slot {
            Some((known, snapshot)) if known == key => Some(snapshot.clone()),
            _ => None,
        }
    })
}

pub(crate) fn store_snapshot(key: SnapshotKey, snapshot: Rc<ThreadSnapshot>) {
    SNAPSHOT.with(|slot| *slot.borrow_mut() = Some((key, snapshot)));
}

fn share(cache: &mut HashMap<String, Arc<Vec<(String, String)>>>, thread_id: &str, current: &[(String, String)]) -> Arc<Vec<(String, String)>> {
    if let Some(known) = cache.get(thread_id).filter(|known| known.as_slice() == current) {
        return known.clone();
    }
    let fresh = Arc::new(current.to_vec());
    cache.insert(thread_id.to_string(), fresh.clone());
    fresh
}

pub(crate) fn shared_models(thread_id: &str, models: &[(String, String)]) -> Arc<Vec<(String, String)>> {
    SHARED.with(|shared| share(&mut shared.borrow_mut().models, thread_id, models))
}

pub(crate) fn shared_plan(thread_id: &str, plan: &[(String, String)]) -> Arc<Vec<(String, String)>> {
    SHARED.with(|shared| share(&mut shared.borrow_mut().plans, thread_id, plan))
}

/// Drops cached lists of every thread except `thread_id`, so deleted threads do not stay in memory.
pub(crate) fn retain_thread_lists(thread_id: &str) {
    SHARED.with(|shared| {
        let mut shared = shared.borrow_mut();
        shared.models.retain(|known, _| known == thread_id);
        shared.plans.retain(|known, _| known == thread_id);
    });
}

pub(crate) fn clear_cached_snapshot() {
    SNAPSHOT.with(|slot| *slot.borrow_mut() = None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn retaining_a_thread_drops_the_other_thread_lists() {
        let first = vec![("a".to_string(), "A".to_string())];
        let one = shared_models("old", &first);
        let two = shared_plan("old", &first);
        let kept = shared_models("kept", &first);
        retain_thread_lists("kept");
        let one_again = shared_models("old", &first);
        let two_again = shared_plan("old", &first);
        assert!(!Arc::ptr_eq(&one, &one_again));
        assert!(!Arc::ptr_eq(&two, &two_again));
        assert!(Arc::ptr_eq(&kept, &shared_models("kept", &first)));
    }

    #[::core::prelude::v1::test]
    fn same_list_is_shared_and_changed_list_is_new() {
        let first = vec![("a".to_string(), "A".to_string())];
        let one = shared_models("t", &first);
        let two = shared_models("t", &first);
        assert!(Arc::ptr_eq(&one, &two));
        let three = shared_models("t", &[]);
        assert!(!Arc::ptr_eq(&one, &three));
    }
}
