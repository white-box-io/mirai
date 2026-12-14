//! Who started whom: the parent link between threads, and the limits on threads starting threads.

use agent::thread::Thread;

/// Levels below a thread you started: you -> worker (1) -> sub-worker (2). A sub-worker starts nothing.
pub const MAX_DEPTH: usize = 2;
/// Workers of one thread that may run at the same time.
pub const MAX_RUNNING_CHILDREN: usize = 6;

/// How many parents sit above the thread: 0 for a thread you started yourself or an unknown id.
pub fn depth_of(threads: &[Thread], thread_id: &str) -> usize {
    let mut depth = 0;
    let mut current = thread_id;
    while let Some(parent_id) = threads.iter().find(|thread| thread.id == current).and_then(|thread| thread.parent_thread_id.as_deref()) {
        depth += 1;
        if depth > MAX_DEPTH + 8 {
            break;
        }
        current = parent_id;
    }
    depth
}

pub fn running_children(threads: &[Thread], parent_id: &str) -> usize {
    threads.iter().filter(|thread| thread.parent_thread_id.as_deref() == Some(parent_id) && thread.is_busy()).count()
}

/// Why `parent_id` may not start another thread now, or None when it may.
pub fn refusal_to_start(threads: &[Thread], parent_id: &str) -> Option<String> {
    if depth_of(threads, parent_id) >= MAX_DEPTH {
        return Some(format!("depth limit: workers may start workers only {MAX_DEPTH} levels down. Do this task yourself, or report back to the thread that started you."));
    }
    let running = running_children(threads, parent_id);
    if running >= MAX_RUNNING_CHILDREN {
        return Some(format!("limit: this thread already has {running} running workers (max {MAX_RUNNING_CHILDREN}). Wait for one to finish (thread_wait), then start the next."));
    }
    None
}

/// True when `caller` may act on `thread` as its reviewer: you (no caller) always, a thread only for its own workers.
pub fn is_reviewed_by(thread: &Thread, caller: Option<&str>) -> bool {
    match caller {
        None => true,
        Some(caller_id) => thread.parent_thread_id.as_deref() == Some(caller_id),
    }
}

/// The parent exists and is not archived: it can still be woken with a note.
pub fn parent_is_live<'a>(threads: &'a [Thread], thread: &Thread) -> Option<&'a Thread> {
    let parent_id = thread.parent_thread_id.as_deref()?;
    threads.iter().find(|candidate| candidate.id == parent_id && !candidate.archived)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent::thread::ThreadState;

    fn thread_with_parent(parent: Option<&str>) -> Thread {
        let mut thread = Thread::new(0, "F:\\app".into());
        thread.parent_thread_id = parent.map(String::from);
        thread
    }

    fn chain_of_three() -> Vec<Thread> {
        let user_thread = thread_with_parent(None);
        let worker = thread_with_parent(Some(&user_thread.id));
        let sub_worker = thread_with_parent(Some(&worker.id));
        vec![user_thread, worker, sub_worker]
    }

    #[test]
    fn depth_counts_parents() {
        let threads = chain_of_three();
        assert_eq!(depth_of(&threads, &threads[0].id), 0);
        assert_eq!(depth_of(&threads, &threads[1].id), 1);
        assert_eq!(depth_of(&threads, &threads[2].id), 2);
        assert_eq!(depth_of(&threads, "unknown"), 0);
    }

    #[test]
    fn a_parent_loop_does_not_hang() {
        let mut threads = chain_of_three();
        threads[0].parent_thread_id = Some(threads[2].id.clone());
        assert!(depth_of(&threads, &threads[2].id) > MAX_DEPTH);
    }

    #[test]
    fn sub_worker_may_not_start_more() {
        let threads = chain_of_three();
        assert!(refusal_to_start(&threads, &threads[0].id).is_none());
        assert!(refusal_to_start(&threads, &threads[1].id).is_none());
        assert!(refusal_to_start(&threads, &threads[2].id).unwrap().contains("depth limit"));
    }

    #[test]
    fn running_children_are_capped() {
        let mut threads = vec![thread_with_parent(None)];
        let parent_id = threads[0].id.clone();
        for _ in 0..MAX_RUNNING_CHILDREN {
            let mut child = thread_with_parent(Some(&parent_id));
            child.state = ThreadState::Running;
            threads.push(child);
        }
        assert!(refusal_to_start(&threads, &parent_id).unwrap().contains("running workers"));
        threads[1].state = ThreadState::Idle;
        assert!(refusal_to_start(&threads, &parent_id).is_none());
    }

    #[test]
    fn only_the_parent_reviews() {
        let threads = chain_of_three();
        let worker = &threads[1];
        assert!(is_reviewed_by(worker, None));
        assert!(is_reviewed_by(worker, Some(&threads[0].id)));
        assert!(!is_reviewed_by(worker, Some(&threads[2].id)));
        assert!(!is_reviewed_by(&threads[0], Some(&threads[1].id)));
    }

    #[test]
    fn a_missing_or_archived_parent_is_not_live() {
        let mut threads = chain_of_three();
        assert!(parent_is_live(&threads, &threads[1]).is_some());
        assert!(parent_is_live(&threads, &threads[0]).is_none());
        threads[0].archived = true;
        assert!(parent_is_live(&threads, &threads[1]).is_none());
        let orphan = thread_with_parent(Some("gone"));
        assert!(parent_is_live(&threads, &orphan).is_none());
    }
}
