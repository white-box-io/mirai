//! One preferences snapshot per settings modal render, so rows share one clone instead of each loading their own.

use std::cell::RefCell;

use agent::store::Preferences;

thread_local! {
    static PREFERENCES_SNAPSHOT: RefCell<Option<Preferences>> = const { RefCell::new(None) };
}

pub(super) struct PreferencesSnapshot;

impl Drop for PreferencesSnapshot {
    fn drop(&mut self) {
        PREFERENCES_SNAPSHOT.with(|snapshot| {
            snapshot.borrow_mut().take();
        });
    }
}

pub(super) fn begin_preferences_snapshot() -> PreferencesSnapshot {
    let preferences = agent::store::load_preferences();
    PREFERENCES_SNAPSHOT.with(|snapshot| {
        *snapshot.borrow_mut() = Some(preferences);
    });
    PreferencesSnapshot
}

pub(super) fn with_preferences<R>(read: impl FnOnce(&Preferences) -> R) -> R {
    PREFERENCES_SNAPSHOT.with(|snapshot| {
        let cached = snapshot.borrow();
        if let Some(preferences) = cached.as_ref() {
            return read(preferences);
        }
        drop(cached);
        let preferences = agent::store::load_preferences();
        read(&preferences)
    })
}
