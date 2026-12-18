//! The `updates` setting: auto, notify or off.

use std::str::FromStr;

/// How updates are handled after a check finds a newer version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateMode {
    /// Check and download in the background; apply on restart.
    Auto,
    /// Check and report `UpdateAvailable`; download only when `restart_to_update` is called.
    Notify,
    /// No checks and no downloads.
    Off,
}

impl UpdateMode {
    /// Reads a settings value such as `"auto"`, `"notify"` or `"off"`.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "notify" => Some(Self::Notify),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

impl FromStr for UpdateMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value).ok_or_else(|| format!("unknown updates mode: {value}"))
    }
}
