use std::sync::{Mutex, MutexGuard};

/// Locks a std Mutex and keeps going if another thread panicked while holding it.
pub(crate) trait LockExt<T> {
    fn lock_safe(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_safe(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[::core::prelude::v1::test]
    fn locks_after_a_thread_panicked_holding_it() {
        let shared = Arc::new(Mutex::new(5));
        let for_thread = shared.clone();
        let _ = std::thread::spawn(move || {
            let _guard = for_thread.lock_safe();
            panic!("poison it");
        })
        .join();
        assert_eq!(*shared.lock_safe(), 5);
    }
}
