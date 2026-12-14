//! One-line timing logs on stderr: `mirai-timing: <step> <ms>ms thread=<id> agent=<name> ...`.
//! Cheap enough to stay on. Find slow first replies by reading these lines in order.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

fn first_chunk_waiting() -> &'static Mutex<HashMap<String, (Instant, String)>> {
    static WAITING: OnceLock<Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
    WAITING.get_or_init(Default::default)
}

pub fn log(step: &str, started: Instant, thread_id: &str, agent: &str) {
    log_with(step, started, thread_id, agent, "");
}

pub fn log_with(step: &str, started: Instant, thread_id: &str, agent: &str, detail: &str) {
    write_line(&format!("{step} {}ms thread={thread_id} agent={agent} {detail}", started.elapsed().as_millis()));
}

/// A free-form line in the same log, such as a render counter.
pub fn note(line: &str) {
    write_line(line);
}

/// Writes to stderr and appends to `~/.mirai/timing.log` (the app has no console).
fn write_line(line: &str) {
    use std::io::Write as _;
    eprintln!("mirai-timing: {line}");
    let stamp = chrono::Local::now().format("%H:%M:%S%.3f");
    let log_path = paths::mirai_dir().join("timing.log");
    if is_rotation_check_due() {
        rotate_if_too_big(&log_path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(file, "{stamp} {line}");
    }
}

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
const LINES_BETWEEN_SIZE_CHECKS: usize = 200;
/// A prompt that never got a first chunk is forgotten after this long.
const FIRST_CHUNK_WAIT_LIMIT: std::time::Duration = std::time::Duration::from_secs(5 * 60);

fn is_rotation_check_due() -> bool {
    static LINES_WRITTEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    LINES_WRITTEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed).is_multiple_of(LINES_BETWEEN_SIZE_CHECKS)
}

fn is_over_limit(size_bytes: u64) -> bool {
    size_bytes > MAX_LOG_BYTES
}

/// The full log becomes `timing.log.1` (replacing an older one); the next line starts a fresh log.
fn rotate_if_too_big(log_path: &std::path::Path) {
    let Ok(metadata) = std::fs::metadata(log_path) else { return };
    if is_over_limit(metadata.len()) {
        let _ = std::fs::rename(log_path, log_path.with_extension("log.1"));
    }
}

fn lock_waiting() -> std::sync::MutexGuard<'static, HashMap<String, (Instant, String)>> {
    first_chunk_waiting().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Marks a prompt as sent; the first streamed update for this session logs the wait.
pub fn expect_first_chunk(session_id: &str, started: Instant, label: String) {
    let mut waiting = lock_waiting();
    waiting.retain(|_, (sent_at, _)| sent_at.elapsed() < FIRST_CHUNK_WAIT_LIMIT);
    waiting.insert(session_id.to_string(), (started, label));
}

pub fn first_chunk_seen(session_id: &str) {
    let waiting = lock_waiting().remove(session_id);
    if let Some((started, label)) = waiting {
        write_line(&format!("first_chunk {}ms {label}", started.elapsed().as_millis()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_rotates_only_above_two_megabytes() {
        assert!(!is_over_limit(MAX_LOG_BYTES));
        assert!(is_over_limit(MAX_LOG_BYTES + 1));
    }

    #[test]
    fn old_first_chunk_waits_are_pruned_on_insert() {
        let Some(old) = Instant::now().checked_sub(FIRST_CHUNK_WAIT_LIMIT + std::time::Duration::from_secs(1)) else { return };
        lock_waiting().insert("timing-test-old".into(), (old, "old".into()));
        expect_first_chunk("timing-test-new", Instant::now(), "new".into());
        assert!(!lock_waiting().contains_key("timing-test-old"));
        lock_waiting().remove("timing-test-new");
    }
}
