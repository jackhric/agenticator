use std::sync::atomic::{AtomicU64, Ordering};

use agt_core::ids::IdGen;

/// Ids that count up, in UUID shape: `00000000-0000-4000-8000-000000000001`, …
#[derive(Debug, Default)]
pub struct SequentialIds(AtomicU64);

impl IdGen for SequentialIds {
    fn next_id(&self) -> String {
        let n = self.0.fetch_add(1, Ordering::Relaxed) + 1;
        format!("00000000-0000-4000-8000-{n:012x}")
    }
}
