use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

#[derive(Default)]
struct Planned {
    spell_delay_ms: AtomicU64,
    failing_reads: AtomicU32,
}

#[derive(Clone, Default)]
pub struct Faults {
    planned: Arc<Planned>,
}

impl Faults {
    pub fn slow_spelling(&self, delay: Duration) {
        let millis = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        self.planned.spell_delay_ms.store(millis, Ordering::SeqCst);
    }

    pub fn fail_served_reads(&self, count: u32) {
        self.planned.failing_reads.store(count, Ordering::SeqCst);
    }

    pub(crate) fn spell_delay(&self) -> Duration {
        Duration::from_millis(self.planned.spell_delay_ms.load(Ordering::SeqCst))
    }

    pub(crate) fn take_failed_read(&self) -> bool {
        self.planned
            .failing_reads
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_ok()
    }
}
