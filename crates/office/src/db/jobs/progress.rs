//! Progress numbers and cancel flag shared by pull and import jobs.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

pub type CancelFlag = Arc<AtomicBool>;

pub const CANCELLED: &str = "cancelled";
const REPORT_EVERY: Duration = Duration::from_millis(250);

/// `bytes_total` and `rows_total` are server estimates (table data size and TABLE_ROWS); `rows_done` is exact.
#[derive(Debug, Clone)]
pub struct JobProgress {
    pub stage: String,
    pub tables_done: usize,
    pub tables_total: usize,
    pub current_table: String,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub rows_done: u64,
    pub statements_done: u64,
    pub started: Instant,
    pub rows_total: Option<u64>,
}

impl JobProgress {
    pub fn new(stage: &str) -> Self {
        Self {
            stage: stage.to_string(),
            tables_done: 0,
            tables_total: 0,
            current_table: String::new(),
            bytes_done: 0,
            bytes_total: None,
            rows_done: 0,
            statements_done: 0,
            started: Instant::now(),
            rows_total: None,
        }
    }
}

/// Counts `;` followed by a line break, also when the pair is split between two chunks.
#[derive(Debug, Default)]
pub struct StatementCounter {
    last: u8,
    pub count: u64,
}

impl StatementCounter {
    pub fn feed(&mut self, chunk: &[u8]) {
        let mut previous = self.last;
        for &byte in chunk {
            if byte == b'\r' {
                continue;
            }
            if previous == b';' && byte == b'\n' {
                self.count += 1;
            }
            previous = byte;
        }
        self.last = previous;
    }
}

struct Throttle {
    last: Instant,
}

impl Throttle {
    fn ready(&mut self) -> bool {
        if self.last.elapsed() >= REPORT_EVERY {
            self.last = Instant::now();
            return true;
        }
        false
    }
}

/// Holds the job numbers and calls the caller's report function, at most every 250 ms while streaming.
pub struct Reporter<F: FnMut(&JobProgress)> {
    pub job: JobProgress,
    counter: StatementCounter,
    throttle: Throttle,
    report: F,
}

impl<F: FnMut(&JobProgress)> Reporter<F> {
    pub fn new(stage: &str, report: F) -> Self {
        Self { job: JobProgress::new(stage), counter: StatementCounter::default(), throttle: Throttle { last: Instant::now() }, report }
    }

    pub fn announce(&mut self) {
        (self.report)(&self.job);
        self.throttle.last = Instant::now();
    }

    /// Call for every chunk read from a dump or file.
    pub fn streamed(&mut self, chunk: &[u8]) {
        self.job.bytes_done += chunk.len() as u64;
        let before = self.counter.count;
        self.counter.feed(chunk);
        self.job.statements_done += self.counter.count - before;
        if self.throttle.ready() {
            (self.report)(&self.job);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_statement_ends_across_chunks() {
        let mut counter = StatementCounter::default();
        counter.feed(b"SELECT 1;");
        counter.feed(b"\nSELECT 2;\r\nSELECT 3");
        counter.feed(b";\n");
        assert_eq!(counter.count, 3);
    }

    #[test]
    fn semicolon_inside_a_line_is_not_counted() {
        let mut counter = StatementCounter::default();
        counter.feed(b"a;b\n");
        assert_eq!(counter.count, 0);
    }

    #[test]
    fn reporter_sums_bytes_and_statements() {
        let mut reported = 0;
        let mut reporter = Reporter::new("importing", |_job: &JobProgress| reported += 1);
        reporter.streamed(b"A;\nB;\n");
        assert_eq!(reporter.job.bytes_done, 6);
        assert_eq!(reporter.job.statements_done, 2);
        reporter.announce();
        drop(reporter);
        assert!(reported >= 1);
    }
}
