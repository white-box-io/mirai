use std::sync::atomic::{AtomicU64, Ordering};

static CALLS: AtomicU64 = AtomicU64::new(0);
static BYTES_IN: AtomicU64 = AtomicU64::new(0);
static BYTES_OUT: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub calls: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

impl Snapshot {
    pub fn bytes_saved(&self) -> u64 {
        self.bytes_in.saturating_sub(self.bytes_out)
    }

    pub fn tokens_saved(&self) -> u64 {
        self.bytes_saved() / 4
    }
}

pub fn record(bytes_in: usize, bytes_out: usize) {
    CALLS.fetch_add(1, Ordering::Relaxed);
    BYTES_IN.fetch_add(bytes_in as u64, Ordering::Relaxed);
    BYTES_OUT.fetch_add(bytes_out as u64, Ordering::Relaxed);
}

pub fn snapshot() -> Snapshot {
    Snapshot {
        calls: CALLS.load(Ordering::Relaxed),
        bytes_in: BYTES_IN.load(Ordering::Relaxed),
        bytes_out: BYTES_OUT.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn counts_grow_after_record() {
        let before = snapshot();
        record(4000, 1000);
        let after = snapshot();
        assert!(after.calls > before.calls);
        assert!(after.bytes_in >= before.bytes_in + 4000);
        assert!(after.bytes_saved() >= before.bytes_saved());
    }
}
