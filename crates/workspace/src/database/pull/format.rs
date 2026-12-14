use office::db_jobs::JobProgress;

pub(crate) fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]) }
}

pub(crate) fn format_seconds(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60),
    }
}

/// "just now", "5 min ago", "3 h ago", "2 d ago".
pub(crate) fn format_age(seconds: u64) -> String {
    match seconds {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86399 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86400),
    }
}

/// Fraction done from bytes when the total is known, else from tables.
pub(crate) fn fraction_done(progress: &JobProgress) -> Option<f32> {
    match progress.bytes_total {
        Some(total) if total > 0 => Some((progress.bytes_done as f32 / total as f32).min(1.0)),
        _ if progress.tables_total > 0 => Some(progress.tables_done as f32 / progress.tables_total as f32),
        _ => None,
    }
}

pub(crate) fn bytes_per_second(progress: &JobProgress) -> u64 {
    let elapsed = progress.started.elapsed().as_secs_f64();
    if elapsed < 0.5 { 0 } else { (progress.bytes_done as f64 / elapsed) as u64 }
}

pub(crate) fn seconds_left(progress: &JobProgress) -> Option<u64> {
    let total = progress.bytes_total?;
    let speed = bytes_per_second(progress);
    if speed == 0 {
        return None;
    }
    Some(total.saturating_sub(progress.bytes_done) / speed)
}
