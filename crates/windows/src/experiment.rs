use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use pith_core::log;

pub struct Knobs {
    pub no_hooks: bool,
    pub no_uia: bool,
    pub focus_only: bool,
    pub no_poll: bool,
    pub no_timers: bool,
    pub poll_as_activity: bool,
    pub trace: bool,
}

fn on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| value == "1")
}

pub fn knobs() -> &'static Knobs {
    static KNOBS: OnceLock<Knobs> = OnceLock::new();
    KNOBS.get_or_init(|| Knobs {
        no_hooks: on("PITH_X_NO_HOOKS"),
        no_uia: on("PITH_X_NO_UIA"),
        focus_only: on("PITH_X_FOCUS_ONLY"),
        no_poll: on("PITH_X_NO_POLL"),
        no_timers: on("PITH_X_NO_TIMERS"),
        poll_as_activity: on("PITH_X_POLL_AS_ACTIVITY"),
        trace: on("PITH_X_TRACE"),
    })
}

pub static HOOK_CALLS: AtomicU64 = AtomicU64::new(0);

const REPORT_EVERY: Duration = Duration::from_secs(5);

pub struct Tally {
    since: Instant,
    reads: u64,
    spent: Duration,
    worst: Duration,
}

impl Tally {
    pub fn new() -> Self {
        Self {
            since: Instant::now(),
            reads: 0,
            spent: Duration::ZERO,
            worst: Duration::ZERO,
        }
    }

    pub fn note(&mut self, took: Duration) {
        if !knobs().trace {
            return;
        }
        self.reads += 1;
        self.spent += took;
        self.worst = self.worst.max(took);
        if self.since.elapsed() >= REPORT_EVERY {
            log(&format!(
                "trace: reads={} read_ms={} worst_ms={} events={} window_ms={}",
                self.reads,
                self.spent.as_millis(),
                self.worst.as_millis(),
                HOOK_CALLS.swap(0, Ordering::Relaxed),
                self.since.elapsed().as_millis()
            ));
            *self = Self::new();
        }
    }
}
