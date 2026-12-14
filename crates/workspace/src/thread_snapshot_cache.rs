//! Keeps the big lists of the open thread (models, plan) behind an `Arc`, so a frame that sees the same
//! list again shares it instead of copying it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
struct SharedLists {
    models: HashMap<String, Arc<Vec<(String, String)>>>,
    plans: HashMap<String, Arc<Vec<(String, String)>>>,
}

thread_local! {
    static SHARED: RefCell<SharedLists> = RefCell::new(SharedLists::default());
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

#[cfg(test)]
mod tests {
    use super::*;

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
