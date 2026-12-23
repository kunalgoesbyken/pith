use crate::field::pace::IDLE_TICKS;

#[cfg(feature = "testing")]
use std::sync::Arc;
#[cfg(feature = "testing")]
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
#[cfg(feature = "testing")]
use std::time::Duration;

#[cfg(feature = "testing")]
#[derive(Default)]
struct Planned {
    spell_delay_ms: AtomicU64,
    read_delay_ms: AtomicU64,
    failing_reads: AtomicU32,
    lost_reads: AtomicU32,
    reads: AtomicU64,
    elevated: AtomicBool,
    every_tick: AtomicBool,
}

#[derive(Clone, Default)]
pub struct Faults {
    #[cfg(feature = "testing")]
    planned: Arc<Planned>,
}

#[cfg(feature = "testing")]
fn take_one(planned: &AtomicU32) -> bool {
    planned
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
            left.checked_sub(1)
        })
        .is_ok()
}

#[cfg(feature = "testing")]
impl Faults {
    pub fn slow_spelling(&self, delay: Duration) {
        let millis = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        self.planned.spell_delay_ms.store(millis, Ordering::SeqCst);
    }

    pub fn slow_reads(&self, delay: Duration) {
        let millis = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        self.planned.read_delay_ms.store(millis, Ordering::SeqCst);
    }

    pub fn fail_served_reads(&self, count: u32) {
        self.planned.failing_reads.store(count, Ordering::SeqCst);
    }

    pub fn lose_reads(&self, count: u32) {
        self.planned.lost_reads.store(count, Ordering::SeqCst);
    }

    pub fn pretend_elevated(&self, elevated: bool) {
        self.planned.elevated.store(elevated, Ordering::SeqCst);
    }

    pub fn poll_every_tick(&self, every_tick: bool) {
        self.planned.every_tick.store(every_tick, Ordering::SeqCst);
    }

    pub fn reads(&self) -> u64 {
        self.planned.reads.load(Ordering::SeqCst)
    }

    pub(crate) fn counted_read(&self) {
        self.planned.reads.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn elevated(&self) -> bool {
        self.planned.elevated.load(Ordering::SeqCst)
    }

    pub(crate) fn idle_ticks(&self) -> u32 {
        if self.planned.every_tick.load(Ordering::SeqCst) {
            1
        } else {
            IDLE_TICKS
        }
    }

    pub(crate) fn pause_spelling(&self) {
        let millis = self.planned.spell_delay_ms.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(millis));
    }

    pub(crate) fn pause_read(&self) {
        let millis = self.planned.read_delay_ms.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(millis));
    }

    pub(crate) fn take_failed_read(&self) -> bool {
        take_one(&self.planned.failing_reads)
    }

    pub(crate) fn take_lost_read(&self) -> bool {
        take_one(&self.planned.lost_reads)
    }
}

#[cfg(not(feature = "testing"))]
impl Faults {
    pub(crate) fn counted_read(&self) {}

    pub(crate) fn idle_ticks(&self) -> u32 {
        IDLE_TICKS
    }

    pub(crate) fn elevated(&self) -> bool {
        false
    }

    pub(crate) fn pause_spelling(&self) {}

    pub(crate) fn pause_read(&self) {}

    pub(crate) fn take_lost_read(&self) -> bool {
        false
    }

    pub(crate) fn take_failed_read(&self) -> bool {
        false
    }
}
