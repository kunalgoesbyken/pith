use std::time::Duration;

use crate::checks::diagnostics::{status_line, why_line};
use crate::common::overlay_visible;
use crate::harness::rig::Rig;

const NOTE: &str = "Hello team, here is a short note that I am writing today.";
const SETTLE: Duration = Duration::from_millis(1500);
const IDLE_WINDOW: Duration = Duration::from_secs(3);
const POLL_MS: u64 = 50;
const TICKS_PER_IDLE_READ: u64 = 4;
const SLACK_READS: u64 = 3;
const STATUS_WAIT: Duration = Duration::from_millis(1200);

pub(crate) fn idle_reads_are_spaced_out(rig: &mut Rig) {
    let field = rig.a;
    rig.fresh(field, NOTE);
    rig.settle(SETTLE);
    rig.faults.poll_every_tick(false);
    let before = rig.faults.reads();
    std::thread::sleep(IDLE_WINDOW);
    let reads = rig.faults.reads() - before;
    rig.faults.poll_every_tick(true);
    let ticks = IDLE_WINDOW.as_millis() as u64 / POLL_MS;
    let allowed = ticks / TICKS_PER_IDLE_READ + SLACK_READS;
    rig.check(
        "an idle tracked field is re-read once per four poll ticks, not on every tick",
        reads <= allowed,
        format!("{reads} reads in {ticks} ticks, at most {allowed} allowed"),
    );
    let delivered = rig
        .read(field)
        .is_some_and(|snapshot| snapshot.before.trim_end().ends_with(NOTE));
    rig.check(
        "the spaced-out reads still deliver the field text",
        delivered,
        String::new(),
    );
}

pub(crate) fn elevated_app_shows_in_the_status(rig: &mut Rig) {
    let field = rig.a;
    rig.fresh(field, NOTE);
    rig.settle(SETTLE);
    rig.faults.pretend_elevated(true);
    std::thread::sleep(STATUS_WAIT);
    let blocked = status_line(rig);
    rig.check(
        "an app with higher rights is named in the status line",
        blocked.contains("administrator") && !overlay_visible(),
        format!("status {blocked:?}"),
    );
    let why = why_line(rig);
    rig.check(
        "the same app is explained in plain words, with no button that cannot help",
        why.contains("more rights than Pith") && !why.contains("Resume"),
        format!("why {why:?}"),
    );
    rig.faults.pretend_elevated(false);
    rig.set_enabled(false);
    rig.set_enabled(true);
    std::thread::sleep(STATUS_WAIT);
    let cleared = status_line(rig);
    let why = why_line(rig);
    rig.check(
        "the status line clears when a readable app is back in front",
        !cleared.contains("administrator") && !why.contains("more rights than Pith"),
        format!("status {cleared:?}, why {why:?}"),
    );
}
