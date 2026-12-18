//! Events the updater reports to the app.

/// What happened during a check or download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateEvent {
    /// A newer version exists on GitHub.
    UpdateAvailable { version: String },
    /// The newer version is on disk and can be applied with `restart_to_update`.
    Downloaded { version: String },
    /// The installed version is current.
    UpToDate,
    /// A check or download failed; the app keeps running.
    Failed { reason: String },
    /// Mirai is a portable exe, not a Velopack install. Updates stay off.
    NotInstalled,
}
