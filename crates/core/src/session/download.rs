use std::collections::VecDeque;
use std::time::Duration;

use crate::civil::SECONDS_PER_MINUTE;

const MEGABYTE: u64 = 1_000_000;
const PERMILLE: u128 = 1000;
const MILLIS_PER_SECOND: u128 = 1000;
const SPEED_WINDOW: Duration = Duration::from_secs(5);
const MIN_SPEED_SPAN: Duration = Duration::from_millis(500);
const MIN_UPDATE_GAP: Duration = Duration::from_millis(250);
const MINUTES_PER_HOUR: u64 = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Transfer {
    pub done: u64,
    pub total: u64,
    pub bytes_per_second: Option<u64>,
}

pub fn megabytes(bytes: u64) -> u64 {
    bytes.saturating_add(MEGABYTE / 2) / MEGABYTE
}

impl Transfer {
    pub fn new(done: u64, total: u64) -> Self {
        Self {
            done: if total == 0 { done } else { done.min(total) },
            total,
            bytes_per_second: None,
        }
    }

    pub fn known_total(&self) -> Option<u64> {
        (self.total > 0).then_some(self.total)
    }

    pub fn is_complete(&self) -> bool {
        self.known_total().is_some_and(|total| self.done >= total)
    }

    pub fn permille(&self) -> u32 {
        let Some(total) = self.known_total() else {
            return 0;
        };
        (u128::from(self.done) * PERMILLE / u128::from(total)) as u32
    }

    pub fn percent(&self) -> u64 {
        u64::from(self.permille()) / 10
    }

    pub fn time_left(&self) -> Option<Duration> {
        let total = self.known_total()?;
        let speed = self.bytes_per_second.filter(|speed| *speed > 0)?;
        let left = total.checked_sub(self.done).filter(|left| *left > 0)?;
        Some(Duration::from_secs(left.div_ceil(speed)))
    }

    pub fn describe(&self) -> String {
        let done = megabytes(self.done);
        let Some(total) = self.known_total() else {
            return format!("{done} MB downloaded");
        };
        let sizes = format!("{done} of {} MB", megabytes(total));
        match self.time_left() {
            Some(left) => format!("{sizes}, about {} left", time_text(left)),
            None => sizes,
        }
    }
}

fn time_text(left: Duration) -> String {
    let seconds = left.as_secs().max(1);
    if seconds < SECONDS_PER_MINUTE {
        return format!("{seconds} s");
    }
    let whole_minutes = seconds.div_ceil(SECONDS_PER_MINUTE) * SECONDS_PER_MINUTE;
    duration(whole_minutes, |number| number.to_string())
}

pub fn duration(seconds: u64, number: impl Fn(u64) -> String) -> String {
    let minutes = seconds / SECONDS_PER_MINUTE;
    match (minutes / MINUTES_PER_HOUR, minutes % MINUTES_PER_HOUR) {
        (0, 0) if seconds == 0 => format!("{} min", number(0)),
        (0, 0) => format!("< {} min", number(1)),
        (0, minutes) => format!("{} min", number(minutes)),
        (hours, 0) => format!("{} h", number(hours)),
        (hours, minutes) => format!("{} h {} min", number(hours), number(minutes)),
    }
}

pub struct Meter {
    total: u64,
    samples: VecDeque<(Duration, u64)>,
    emitted: Option<Duration>,
}

impl Meter {
    pub fn new(total: u64, resumed: u64) -> Self {
        Self {
            total,
            samples: VecDeque::from([(Duration::ZERO, resumed)]),
            emitted: None,
        }
    }

    pub fn record(&mut self, at: Duration, done: u64) -> Option<Transfer> {
        self.add(at, done);
        let mut transfer = Transfer::new(done, self.total);
        let due = self
            .emitted
            .is_none_or(|last| at.saturating_sub(last) >= MIN_UPDATE_GAP);
        if !due && !transfer.is_complete() {
            return None;
        }
        self.emitted = Some(at);
        transfer.bytes_per_second = self.speed(at, done);
        Some(transfer)
    }

    fn add(&mut self, at: Duration, done: u64) {
        let newest = self
            .samples
            .back()
            .map_or(Duration::ZERO, |(time, _)| *time);
        self.samples.push_back((at.max(newest), done));
        let oldest_kept = at.saturating_sub(SPEED_WINDOW);
        while self.samples.len() > 2 && self.samples[1].0 <= oldest_kept {
            self.samples.pop_front();
        }
    }

    fn speed(&self, at: Duration, done: u64) -> Option<u64> {
        let (since, before) = *self.samples.front()?;
        let span = at.saturating_sub(since);
        if span < MIN_SPEED_SPAN {
            return None;
        }
        let bytes = u128::from(done.saturating_sub(before));
        Some((bytes * MILLIS_PER_SECOND / span.as_millis().max(1)) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn feed(meter: &mut Meter, steps: &[(u64, u64)]) -> Option<Transfer> {
        let mut last = None;
        for (millis, done) in steps {
            last = meter.record(Duration::from_millis(*millis), *done);
        }
        last
    }

    fn at(seconds: u64, done: u64) -> (u64, u64) {
        (seconds * 1000, done)
    }

    #[test]
    fn unknown_total_reports_bytes_without_percent_or_time() {
        let mut meter = Meter::new(0, 0);
        let transfer = meter.record(SECOND, 120_000_000).unwrap();
        assert_eq!(transfer.permille(), 0);
        assert_eq!(transfer.time_left(), None);
        assert_eq!(transfer.describe(), "120 MB downloaded");
    }

    #[test]
    fn updates_are_throttled_but_the_first_and_the_last_always_pass() {
        let mut meter = Meter::new(1000, 0);
        let mut emitted = Vec::new();
        for step in 0..=20u64 {
            let transfer = meter.record(Duration::from_millis(step * 50), step * 40);
            emitted.push((step * 50, transfer.is_some()));
        }
        let shown: Vec<u64> = emitted.iter().filter(|e| e.1).map(|e| e.0).collect();
        assert_eq!(shown, [0, 250, 500, 750, 1000]);
        let mut meter = Meter::new(1000, 0);
        assert!(meter.record(Duration::ZERO, 1).is_some());
        assert!(meter.record(Duration::from_millis(10), 2).is_none());
        let last = meter.record(Duration::from_millis(20), 1000).unwrap();
        assert!(last.is_complete());
    }

    #[test]
    fn steady_speed_gives_the_time_left() {
        let mut meter = Meter::new(100_000_000, 0);
        let steps: Vec<(u64, u64)> = (0..=60).step_by(10).map(|s| at(s, s * 1_000_000)).collect();
        let transfer = feed(&mut meter, &steps).unwrap();
        assert_eq!(transfer.bytes_per_second, Some(1_000_000));
        assert_eq!(transfer.time_left(), Some(Duration::from_secs(40)));
        assert_eq!(transfer.describe(), "60 of 100 MB, about 40 s left");
    }

    #[test]
    fn a_resumed_download_measures_only_the_new_bytes() {
        let mut meter = Meter::new(300_000_000, 100_000_000);
        let transfer = meter.record(SECOND, 150_000_000).unwrap();
        assert_eq!(transfer.bytes_per_second, Some(50_000_000));
        assert_eq!(transfer.time_left(), Some(Duration::from_secs(3)));
    }

    #[test]
    fn a_stalled_connection_reads_as_no_speed_and_no_time_left() {
        let mut meter = Meter::new(100_000_000, 0);
        let steps: Vec<(u64, u64)> = (0..=6).map(|s| at(s, 10_000_000)).collect();
        let transfer = feed(&mut meter, &steps).unwrap();
        assert_eq!(transfer.bytes_per_second, Some(0));
        assert_eq!(transfer.time_left(), None);
        assert_eq!(transfer.describe(), "10 of 100 MB");
    }

    #[test]
    fn only_the_last_few_seconds_count_towards_the_speed() {
        let mut meter = Meter::new(1_000_000_000, 0);
        let mut steps = vec![at(0, 0), at(1, 500_000_000)];
        steps.extend((2..=12).map(|s| at(s, 500_000_000 + (s - 1) * 1_000_000)));
        let transfer = feed(&mut meter, &steps).unwrap();
        assert_eq!(transfer.bytes_per_second, Some(1_000_000));
    }

    #[test]
    fn a_total_smaller_than_the_bytes_is_clamped() {
        let mut meter = Meter::new(100, 0);
        let transfer = meter.record(SECOND, 250).unwrap();
        assert_eq!((transfer.done, transfer.permille()), (100, 1000));
        assert_eq!(transfer.time_left(), None);
        assert!(transfer.is_complete());
    }

    #[test]
    fn a_clock_that_goes_backwards_does_not_panic() {
        let mut meter = Meter::new(1000, 0);
        meter.record(Duration::from_secs(5), 100);
        assert!(meter.record(Duration::from_secs(2), 200).is_none());
        assert!(meter.record(Duration::from_secs(6), 300).is_some());
    }

    #[test]
    fn the_time_left_reads_in_plain_units() {
        let rows = [
            (1, "1 s"),
            (59, "59 s"),
            (61, "2 min"),
            (3600, "1 h"),
            (3700, "1 h 2 min"),
        ];
        for (seconds, expected) in rows {
            assert_eq!(time_text(Duration::from_secs(seconds)), expected);
        }
        assert_eq!(time_text(Duration::ZERO), "1 s");
    }

    #[test]
    fn sizes_round_to_whole_megabytes_and_never_overflow() {
        let transfer = Transfer::new(270_589_952 / 2, 270_589_952);
        assert_eq!(transfer.describe(), "135 of 271 MB");
        assert_eq!(transfer.percent(), 50);
        let huge = Transfer::new(u64::MAX - 1, u64::MAX);
        assert_eq!(huge.permille(), 999);
        assert_eq!(Transfer::new(5, 0).permille(), 0);
    }

    #[test]
    fn durations_round_down_to_whole_minutes() {
        let plain = |value: u64| value.to_string();
        for (seconds, label) in [
            (0, "0 min"),
            (1, "< 1 min"),
            (59, "< 1 min"),
            (60, "1 min"),
            (3_599, "59 min"),
            (3_600, "1 h"),
            (3_660, "1 h 1 min"),
            (90_000, "25 h"),
        ] {
            assert_eq!(duration(seconds, plain), label, "{seconds}");
        }
    }
}
