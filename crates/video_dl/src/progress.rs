//! One progress line from yt-dlp, printed by our `--progress-template`:
//! `MIRAI|downloaded|total|estimate|speed|eta|playlist_index`. Missing values are `NA`.

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Progress {
    pub percent: f32,
    pub speed_bytes: Option<f64>,
    pub eta_seconds: Option<u64>,
    pub playlist_index: Option<u32>,
}

pub const PROGRESS_TEMPLATE: &str = "download:MIRAI|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(info.playlist_index)s";

fn number(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|value| value.is_finite())
}

pub fn parse_progress_line(line: &str) -> Option<Progress> {
    let fields: Vec<&str> = line.trim().strip_prefix("MIRAI|")?.split('|').collect();
    if fields.len() < 6 {
        return None;
    }
    let downloaded = number(fields[0])?;
    let total = number(fields[1]).or_else(|| number(fields[2])).filter(|total| *total > 0.0)?;
    Some(Progress {
        percent: ((downloaded / total) * 100.0).clamp(0.0, 100.0) as f32,
        speed_bytes: number(fields[3]),
        eta_seconds: number(fields[4]).map(|eta| eta as u64),
        playlist_index: fields.get(5).and_then(|index| index.trim().parse().ok()),
    })
}

pub fn format_speed(bytes_per_second: f64) -> String {
    let megabytes = bytes_per_second / 1_048_576.0;
    if megabytes >= 1.0 { format!("{megabytes:.1} MB/s") } else { format!("{:.0} KB/s", bytes_per_second / 1024.0) }
}

pub fn format_eta(seconds: u64) -> String {
    if seconds >= 3600 { format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) } else { format!("{}:{:02}", seconds / 60, seconds % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn full_line_is_parsed() {
        let progress = parse_progress_line("MIRAI|512|1024|NA|2097152.5|12|NA").unwrap();
        assert_eq!(progress.percent, 50.0);
        assert_eq!(progress.eta_seconds, Some(12));
        assert_eq!(progress.speed_bytes, Some(2097152.5));
        assert_eq!(progress.playlist_index, None);
    }

    #[::core::prelude::v1::test]
    fn estimate_is_used_when_total_is_missing() {
        let progress = parse_progress_line("MIRAI|250|NA|1000|NA|NA|3").unwrap();
        assert_eq!(progress.percent, 25.0);
        assert_eq!(progress.speed_bytes, None);
        assert_eq!(progress.playlist_index, Some(3));
    }

    #[::core::prelude::v1::test]
    fn other_lines_are_ignored() {
        assert!(parse_progress_line("[youtube] Extracting URL").is_none());
        assert!(parse_progress_line("MIRAI|NA|NA|NA|NA|NA|NA").is_none());
    }

    #[::core::prelude::v1::test]
    fn speed_and_eta_text() {
        assert_eq!(format_speed(2_097_152.0), "2.0 MB/s");
        assert_eq!(format_speed(51_200.0), "50 KB/s");
        assert_eq!(format_eta(75), "1:15");
        assert_eq!(format_eta(3725), "1:02:05");
    }
}
