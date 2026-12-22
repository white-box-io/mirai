//! Quota per provider for the sidebar meter: the account with the most room left speaks for its provider.
//! Codex and Kiro report a quota; any provider at its limit shows "at limit" with the reset time.

use agent::quota::{Quota, QuotaWindow};
use hub::Hub;

pub const METER_CELLS: usize = 20;
/// Above this share used, the used cells turn amber.
const WARN_USED: f32 = 0.8;
/// The last used cells turn red when this close to the end.
const RED_CELLS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellTone {
    Used,
    Warn,
    End,
    Empty,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaRow {
    pub provider: String,
    /// "38% left", "26 cr left", "at limit".
    pub left: String,
    /// "resets in 4h", or empty when unknown.
    pub resets: String,
    /// 0.0 to 1.0.
    pub used: f32,
}

impl QuotaRow {
    pub fn is_low(&self) -> bool {
        self.used > WARN_USED
    }
}

/// The 20 cells of a meter, left to right.
pub fn cells(used: f32) -> Vec<CellTone> {
    let used_cells = ((used.clamp(0., 1.) * METER_CELLS as f32).round() as usize).min(METER_CELLS);
    let warn = used > WARN_USED;
    (0..METER_CELLS)
        .map(|index| match index {
            index if index >= used_cells => CellTone::Empty,
            index if warn && index + RED_CELLS >= used_cells => CellTone::End,
            _ if warn => CellTone::Warn,
            _ => CellTone::Used,
        })
        .collect()
}

/// The window that is fullest: it decides how much room is left.
fn tightest(quota: &Quota) -> Option<&QuotaWindow> {
    [&quota.primary, &quota.secondary].into_iter().flatten().max_by(|left, right| left.used_percent.total_cmp(&right.used_percent))
}

fn row_from_quota(provider: &str, quota: &Quota) -> Option<QuotaRow> {
    let window = tightest(quota)?;
    let used = (window.used_percent / 100.).clamp(0., 1.);
    let left = match (window.credits_used, window.credits_limit) {
        (Some(credits_used), Some(limit)) if limit > 0. => format!("{} cr left", (limit - credits_used).max(0.).round() as i64),
        _ => format!("{}% left", (100. - window.used_percent).clamp(0., 100.).round() as i64),
    };
    let resets = window.resets_at.map(|at| format!("resets {}", agent::quota::until(at))).unwrap_or_default();
    Some(QuotaRow { provider: provider.to_string(), left, resets, used: if quota.reached { 1. } else { used } })
}

fn limited_row(provider: &str, reset_iso: &str) -> QuotaRow {
    let resets = chrono::DateTime::parse_from_rfc3339(reset_iso).map(|time| format!("resets {}", agent::quota::until(time.timestamp().max(0) as u64))).unwrap_or_default();
    QuotaRow { provider: provider.to_string(), left: "at limit".into(), resets, used: 1. }
}

/// One row per provider that has something to say, in the pool's order.
pub fn quota_rows(hub: &Hub) -> Vec<QuotaRow> {
    let mut rows: Vec<QuotaRow> = Vec::new();
    for slot in hub.pool.all_agents() {
        if slot.hidden.load(std::sync::atomic::Ordering::Relaxed) {
            continue;
        }
        let provider = slot.spec.provider.clone();
        let status = slot.locked_status();
        let row = match (&status.quota, &status.limit) {
            (Some(quota), _) => row_from_quota(&provider, quota),
            (None, Some(limit)) => Some(limited_row(&provider, &limit.reset_at)),
            (None, None) => agent::quota_cache::recall(&slot.spec.id).and_then(|cached| row_from_quota(&provider, &cached.quota)),
        };
        drop(status);
        let Some(row) = row else { continue };
        match rows.iter_mut().find(|known| known.provider == provider) {
            Some(known) if row.used < known.used => *known = row,
            Some(_) => {}
            None => rows.push(row),
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_turns_amber_and_red_near_the_end() {
        let calm = cells(0.62);
        assert_eq!(calm.iter().filter(|tone| **tone == CellTone::Used).count(), 12);
        assert!(!calm.contains(&CellTone::Warn));
        let low = cells(0.88);
        assert_eq!(low.iter().filter(|tone| **tone == CellTone::End).count(), 2);
        assert_eq!(low.iter().filter(|tone| **tone == CellTone::Warn).count(), 16);
        assert_eq!(low.iter().filter(|tone| **tone == CellTone::Empty).count(), 2);
    }
}
