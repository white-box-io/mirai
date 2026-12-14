//! Unix time to dates and dates to Unix time.

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone as _, Utc};

/// Numbers this big or bigger are read as milliseconds.
const MILLISECOND_LIMIT: i64 = 100_000_000_000;

fn describe(moment: DateTime<Utc>) -> String {
    let local = moment.with_timezone(&Local);
    format!(
        "UTC: {}\nLocal: {}\nUnix seconds: {}\nUnix milliseconds: {}",
        moment.to_rfc3339_opts(SecondsFormat::Millis, true),
        local.to_rfc3339_opts(SecondsFormat::Millis, false),
        moment.timestamp(),
        moment.timestamp_millis()
    )
}

/// Unix seconds or milliseconds (empty means now) as UTC and local dates.
pub(super) fn timestamp_to_dates(input: &str) -> Result<String, String> {
    let text = input.trim();
    if text.is_empty() {
        return Ok(describe(Utc::now()));
    }
    let number: i64 = text.parse().map_err(|_| "Enter a Unix time such as 1700000000".to_string())?;
    let moment = if number.abs() >= MILLISECOND_LIMIT { Utc.timestamp_millis_opt(number).single() } else { Utc.timestamp_opt(number, 0).single() };
    moment.map(describe).ok_or_else(|| "That time is out of range".to_string())
}

fn parse_date(text: &str) -> Option<DateTime<Utc>> {
    if let Ok(moment) = DateTime::parse_from_rfc3339(text) {
        return Some(moment.with_timezone(&Utc));
    }
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
            return Some(naive.and_utc());
        }
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d").ok().and_then(|date| date.and_hms_opt(0, 0, 0)).map(|naive| naive.and_utc())
}

/// An ISO date (with a zone, or read as UTC when it has none) as Unix time.
pub(super) fn dates_to_timestamp(input: &str) -> Result<String, String> {
    parse_date(input.trim()).map(describe).ok_or_else(|| "Enter a date such as 2024-05-17T10:30:00Z or 2024-05-17".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn seconds_become_a_utc_date() {
        let text = timestamp_to_dates("1700000000").unwrap();
        assert!(text.contains("UTC: 2023-11-14T22:13:20.000Z"));
        assert!(text.contains("Unix seconds: 1700000000"));
        assert!(text.contains("Unix milliseconds: 1700000000000"));
    }

    #[::core::prelude::v1::test]
    fn big_numbers_are_milliseconds() {
        assert!(timestamp_to_dates("1700000000123").unwrap().contains("UTC: 2023-11-14T22:13:20.123Z"));
    }

    #[::core::prelude::v1::test]
    fn empty_means_now_and_text_is_refused() {
        assert!(timestamp_to_dates("").unwrap().contains("Unix seconds:"));
        assert!(timestamp_to_dates("yesterday").is_err());
    }

    #[::core::prelude::v1::test]
    fn dates_with_and_without_a_zone_become_unix_time() {
        assert!(dates_to_timestamp("2023-11-14T22:13:20Z").unwrap().contains("Unix seconds: 1700000000"));
        assert!(dates_to_timestamp("2023-11-15T03:43:20+05:30").unwrap().contains("Unix seconds: 1700000000"));
        assert!(dates_to_timestamp("2023-11-14 22:13:20").unwrap().contains("Unix seconds: 1700000000"));
        assert!(dates_to_timestamp("1970-01-02").unwrap().contains("Unix seconds: 86400"));
        assert!(dates_to_timestamp("soon").is_err());
    }
}
