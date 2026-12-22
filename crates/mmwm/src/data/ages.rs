//! Short ages and clock times for rows: "now", "12m", "1h", "3d"; "3:02 PM"; "Updated Dec 22, 3:12 PM".

use chrono::{Local, TimeZone as _};

/// "now", "12m", "1h", "3d", "5w" for `seconds` ago.
pub fn short_age(seconds: u64) -> String {
    match seconds {
        0..60 => "now".into(),
        60..3_600 => format!("{}m", seconds / 60),
        3_600..86_400 => format!("{}h", seconds / 3_600),
        86_400..604_800 => format!("{}d", seconds / 86_400),
        _ => format!("{}w", seconds / 604_800),
    }
}

/// The age of a unix time, measured from now.
pub fn age_of(unix_seconds: u64) -> String {
    short_age(agent::quota::now_seconds().saturating_sub(unix_seconds))
}

/// "3:02 PM", like the times the rest of the app shows.
pub fn clock(unix_seconds: u64) -> String {
    Local.timestamp_opt(unix_seconds as i64, 0).single().map(|time| time.format("%-I:%M %p").to_string()).unwrap_or_default()
}

/// "3:02" without AM/PM, for the activity list.
pub fn short_clock(unix_seconds: u64) -> String {
    Local.timestamp_opt(unix_seconds as i64, 0).single().map(|time| time.format("%-I:%M").to_string()).unwrap_or_default()
}

/// "Dec 22, 3:12 PM".
pub fn date_and_clock(unix_seconds: u64) -> String {
    Local.timestamp_opt(unix_seconds as i64, 0).single().map(|time| time.format("%b %-d, %-I:%M %p").to_string()).unwrap_or_default()
}

/// "Today", "Yesterday" or "Dec 20", for grouping the history by day.
pub fn day_label(unix_seconds: u64) -> String {
    let Some(time) = Local.timestamp_opt(unix_seconds as i64, 0).single() else { return String::new() };
    let today = Local::now().date_naive();
    match (today - time.date_naive()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => time.format("%b %-d").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::short_age;

    #[test]
    fn ages_read_short() {
        assert_eq!(short_age(5), "now");
        assert_eq!(short_age(12 * 60), "12m");
        assert_eq!(short_age(3_700), "1h");
        assert_eq!(short_age(3 * 86_400), "3d");
        assert_eq!(short_age(15 * 86_400), "2w");
    }
}
