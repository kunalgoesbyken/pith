use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::civil::SECONDS_PER_MINUTE;
use crate::files::write_atomically;
use crate::log::log;
use crate::{Config, app_name};

const MINUTES_PER_DAY: u32 = 24 * 60;
const MINUTES_PER_HOUR: u32 = 60;
pub const APP_PAUSE_MINUTES: u32 = 15;
pub const AUTO_PAUSE_MINUTES: u32 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseSpan {
    Minutes(u32),
    UntilMidnight,
    UntilResumed,
}

impl PauseSpan {
    pub const CHOICES: [Self; 4] = [
        Self::Minutes(15),
        Self::Minutes(60),
        Self::UntilMidnight,
        Self::UntilResumed,
    ];

    pub const MEMORY_CHOICES: [Self; 4] = [
        Self::Minutes(30),
        Self::Minutes(60),
        Self::UntilMidnight,
        Self::UntilResumed,
    ];

    pub fn short_label(self) -> String {
        match self {
            Self::Minutes(minutes) if minutes % MINUTES_PER_HOUR == 0 => {
                match minutes / MINUTES_PER_HOUR {
                    1 => "1 hour".to_string(),
                    hours => format!("{hours} hours"),
                }
            }
            Self::Minutes(minutes) => format!("{minutes} min"),
            Self::UntilMidnight => "Until midnight".to_string(),
            Self::UntilResumed => "Until I resume".to_string(),
        }
    }

    fn duration_phrase(self) -> String {
        match self {
            Self::UntilMidnight => "until midnight".to_string(),
            Self::UntilResumed => "until I resume".to_string(),
            Self::Minutes(_) => format!("for {}", self.short_label()),
        }
    }

    pub fn label(self) -> String {
        format!("Pause {}", self.duration_phrase())
    }

    pub fn memory_label(self) -> String {
        format!("Pause memory {}", self.duration_phrase())
    }

    fn minutes(self, clock: (u32, u32)) -> Option<u32> {
        match self {
            Self::Minutes(minutes) => Some(minutes),
            Self::UntilMidnight => {
                Some(MINUTES_PER_DAY - ((clock.0 % 24) * MINUTES_PER_HOUR + clock.1 % 60))
            }
            Self::UntilResumed => None,
        }
    }
}

pub fn clock_after(hour: u32, minute: u32, minutes: u32) -> String {
    let start = (hour % 24) * 60 + minute % 60;
    let end = (start + minutes % MINUTES_PER_DAY) % MINUTES_PER_DAY;
    format!("{:02}:{:02}", end / 60, end % 60)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pause {
    Until(String),
    UntilResumed,
    BatterySaver,
}

struct UserPause {
    shown: Pause,
    ends: Option<SystemTime>,
}

impl UserPause {
    fn begin(span: PauseSpan, clock: (u32, u32), now: SystemTime) -> Self {
        match span.minutes(clock) {
            None => Self {
                shown: Pause::UntilResumed,
                ends: None,
            },
            Some(minutes) => Self {
                shown: Pause::Until(clock_after(clock.0, clock.1, minutes)),
                ends: now.checked_add(Duration::from_secs(u64::from(minutes) * SECONDS_PER_MINUTE)),
            },
        }
    }

    fn until_resumed() -> Self {
        Self {
            shown: Pause::UntilResumed,
            ends: None,
        }
    }

    fn render(&self, kind: &str) -> String {
        match (&self.shown, self.ends) {
            (Pause::Until(clock), Some(ends)) => {
                let ends = ends
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs());
                format!("{kind} {ends} {clock}\n")
            }
            _ => format!("{kind}\n"),
        }
    }

    fn parse(line: &str) -> Option<(&str, Self)> {
        let mut words = line.split_whitespace();
        let kind = words.next()?;
        let pause = match (
            words.next().and_then(|ends| ends.parse().ok()),
            words.next(),
        ) {
            (Some(ends), Some(clock)) => Self {
                shown: Pause::Until(clock.to_string()),
                ends: UNIX_EPOCH.checked_add(Duration::from_secs(ends)),
            },
            _ => Self::until_resumed(),
        };
        Some((kind, pause))
    }

    fn lapses(slot: &mut Option<Self>, now: SystemTime) -> bool {
        let due = slot
            .as_ref()
            .and_then(|pause| pause.ends)
            .is_some_and(|ends| now >= ends);
        if due {
            *slot = None;
        }
        due
    }

    fn runs_out(slot: &Option<Self>) -> bool {
        slot.as_ref().is_some_and(|pause| pause.ends.is_some())
    }
}

struct AppPause {
    app: String,
    shown: String,
    ends: SystemTime,
}

#[derive(Default)]
pub struct Pauses {
    user: Option<UserPause>,
    memory: Option<UserPause>,
    apps: Vec<AppPause>,
    battery_saver: bool,
    model_released: bool,
    kept: Option<PathBuf>,
}

const KEPT_SUGGESTIONS: &str = "suggestions";
const KEPT_MEMORY: &str = "memory";
pub const PAUSE_FILE: &str = "paused";
pub const PAUSE_KEPT_NOTICE: &str =
    "Pith is still paused from last time. Choose Resume in Pith's menu to start suggesting again.";

impl Pauses {
    pub fn keep_in(&mut self, file: PathBuf, now: SystemTime) -> bool {
        if file.is_file() {
            let content = std::fs::read_to_string(&file).unwrap_or_default();
            for (kind, pause) in content.lines().filter_map(UserPause::parse) {
                match kind {
                    KEPT_SUGGESTIONS => self.user = Some(pause),
                    KEPT_MEMORY => self.memory = Some(pause),
                    _ => {}
                }
            }
            if self.user.is_none() && self.memory.is_none() {
                self.user = Some(UserPause::until_resumed());
                self.memory = Some(UserPause::until_resumed());
            }
        }
        self.kept = Some(file);
        self.expire(now);
        self.by_user()
    }

    fn remember(&self) {
        let Some(file) = &self.kept else { return };
        let content: String = [(KEPT_SUGGESTIONS, &self.user), (KEPT_MEMORY, &self.memory)]
            .into_iter()
            .filter_map(|(kind, pause)| pause.as_ref().map(|pause| pause.render(kind)))
            .collect();
        let outcome = if content.is_empty() {
            match std::fs::remove_file(file) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        } else {
            write_atomically(file, &content)
        };
        if let Err(error) = outcome {
            log(&format!("pause not saved: {error}"));
        }
    }

    pub fn start(&mut self, span: PauseSpan, clock: (u32, u32), now: SystemTime) {
        self.user = Some(UserPause::begin(span, clock, now));
        self.remember();
    }

    pub fn resume(&mut self) -> bool {
        let resumed = self.user.take().is_some();
        if resumed {
            self.remember();
        }
        resumed
    }

    pub fn start_memory(&mut self, span: PauseSpan, clock: (u32, u32), now: SystemTime) {
        self.memory = Some(UserPause::begin(span, clock, now));
        self.remember();
    }

    pub fn resume_memory(&mut self) -> bool {
        let resumed = self.memory.take().is_some();
        if resumed {
            self.remember();
        }
        resumed
    }

    pub fn memory_paused(&self) -> bool {
        self.memory.is_some()
    }

    pub fn shown_memory(&self) -> Option<Pause> {
        self.memory.as_ref().map(|pause| pause.shown.clone())
    }

    pub fn start_app(
        &mut self,
        config: &Config,
        app: &str,
        clock: (u32, u32),
        now: SystemTime,
    ) -> bool {
        let Some(ends) = now.checked_add(Duration::from_secs(
            u64::from(APP_PAUSE_MINUTES) * SECONDS_PER_MINUTE,
        )) else {
            return false;
        };
        self.resume_app(config, app);
        self.apps.push(AppPause {
            app: app_name(app).to_string(),
            shown: clock_after(clock.0, clock.1, APP_PAUSE_MINUTES),
            ends,
        });
        true
    }

    pub fn resume_app(&mut self, config: &Config, app: &str) -> bool {
        let before = self.apps.len();
        self.apps
            .retain(|pause| !config.apps.same_app(&pause.app, app));
        self.apps.len() != before
    }

    pub fn app_until(&self, config: &Config, app: &str) -> Option<&str> {
        self.apps
            .iter()
            .find(|pause| config.apps.same_app(&pause.app, app))
            .map(|pause| pause.shown.as_str())
    }

    pub fn paused_apps(&self) -> impl Iterator<Item = &str> {
        self.apps.iter().map(|pause| pause.app.as_str())
    }

    pub fn expire(&mut self, now: SystemTime) -> bool {
        let before = self.apps.len();
        self.apps.retain(|pause| now < pause.ends);
        let user = UserPause::lapses(&mut self.user, now);
        let memory = UserPause::lapses(&mut self.memory, now);
        if user || memory {
            self.remember();
        }
        user || memory || self.apps.len() != before
    }

    pub fn set_battery_saver(&mut self, on: bool) -> bool {
        let changed = self.battery_saver != on;
        self.battery_saver = on;
        changed
    }

    pub fn by_user(&self) -> bool {
        self.user.is_some()
    }

    pub fn runs_out(&self) -> bool {
        UserPause::runs_out(&self.user)
            || UserPause::runs_out(&self.memory)
            || !self.apps.is_empty()
    }

    fn by_power(&self, config: &Config) -> bool {
        config.enabled && config.pause_on_battery_saver && self.battery_saver
    }

    pub fn active(&self, config: &Config) -> bool {
        self.by_user() || self.by_power(config)
    }

    pub fn shown(&self, config: &Config) -> Option<Pause> {
        self.user
            .as_ref()
            .map(|pause| pause.shown.clone())
            .or_else(|| self.by_power(config).then_some(Pause::BatterySaver))
    }

    pub fn release_model(&mut self, config: &Config) -> bool {
        let paused = self.by_power(config);
        let entering = paused && !self.model_released;
        self.model_released = paused;
        entering
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 1_000_000;

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn after_minutes(minutes: u64) -> SystemTime {
        at(START + minutes * SECONDS_PER_MINUTE)
    }

    fn memory_pause(span: PauseSpan, clock: (u32, u32)) -> Pauses {
        let mut pauses = Pauses::default();
        pauses.start_memory(span, clock, at(START));
        pauses
    }

    #[test]
    fn memory_offers_half_an_hour_an_hour_midnight_and_until_resumed() {
        assert_eq!(
            PauseSpan::MEMORY_CHOICES.map(PauseSpan::memory_label),
            [
                "Pause memory for 30 min",
                "Pause memory for 1 hour",
                "Pause memory until midnight",
                "Pause memory until I resume",
            ]
        );
        assert_eq!(
            PauseSpan::CHOICES.map(PauseSpan::label),
            [
                "Pause for 15 min",
                "Pause for 1 hour",
                "Pause until midnight",
                "Pause until I resume",
            ]
        );
    }

    #[test]
    fn a_timed_memory_pause_shows_when_it_ends_and_leaves_suggestions_on() {
        for (span, clock, until) in [
            (PauseSpan::Minutes(30), (14, 20), "14:50"),
            (PauseSpan::Minutes(60), (23, 50), "00:50"),
            (PauseSpan::UntilMidnight, (14, 20), "00:00"),
            (PauseSpan::UntilMidnight, (23, 59), "00:00"),
            (PauseSpan::UntilMidnight, (0, 0), "00:00"),
        ] {
            let pauses = memory_pause(span, clock);
            assert_eq!(
                pauses.shown_memory(),
                Some(Pause::Until(until.to_string())),
                "{span:?} at {clock:?}"
            );
            assert!(pauses.memory_paused());
            assert!(!pauses.by_user());
            assert!(!pauses.active(&Config::default()));
            assert_eq!(pauses.shown(&Config::default()), None);
        }
    }

    #[test]
    fn until_midnight_lasts_the_minutes_left_in_the_day() {
        for (clock, minutes) in [((14, 20), 580), ((23, 59), 1), ((0, 0), 24 * 60)] {
            let mut pauses = memory_pause(PauseSpan::UntilMidnight, clock);
            assert!(!pauses.expire(at(START + minutes * SECONDS_PER_MINUTE - 1)));
            assert!(pauses.memory_paused(), "{clock:?}");
            assert!(pauses.expire(after_minutes(minutes)));
            assert!(!pauses.memory_paused(), "{clock:?}");
        }
    }

    #[test]
    fn a_memory_pause_ends_exactly_at_its_end_and_reports_it_once() {
        let mut pauses = memory_pause(PauseSpan::Minutes(30), (14, 20));
        assert!(!pauses.expire(after_minutes(30) - Duration::from_millis(1)));
        assert!(pauses.memory_paused());
        assert!(pauses.expire(after_minutes(30)));
        assert!(!pauses.memory_paused());
        assert_eq!(pauses.shown_memory(), None);
        assert!(!pauses.expire(after_minutes(31)));
    }

    #[test]
    fn a_memory_pause_until_resumed_never_ends_by_itself() {
        let mut pauses = memory_pause(PauseSpan::UntilResumed, (14, 20));
        assert_eq!(pauses.shown_memory(), Some(Pause::UntilResumed));
        assert!(!pauses.runs_out());
        assert!(!pauses.expire(after_minutes(100 * 24 * 60)));
        assert!(pauses.memory_paused());
        assert!(pauses.resume_memory());
        assert!(!pauses.resume_memory());
        assert!(!pauses.memory_paused());
    }

    #[test]
    fn a_timed_memory_pause_keeps_the_pause_timer_running() {
        assert!(memory_pause(PauseSpan::Minutes(30), (14, 20)).runs_out());
        assert!(!Pauses::default().runs_out());
    }

    #[test]
    fn a_clock_set_backwards_does_not_end_a_memory_pause() {
        let mut pauses = memory_pause(PauseSpan::Minutes(30), (14, 20));
        assert!(!pauses.expire(at(START - 3600)));
        assert!(pauses.memory_paused());
    }

    #[test]
    fn a_new_memory_pause_replaces_the_old_one() {
        let mut pauses = memory_pause(PauseSpan::Minutes(30), (14, 20));
        pauses.start_memory(PauseSpan::Minutes(60), (14, 25), at(START));
        assert_eq!(pauses.shown_memory(), Some(Pause::Until("15:25".into())));
        assert!(!pauses.expire(after_minutes(30)));
        assert!(pauses.expire(after_minutes(60)));
    }

    #[test]
    fn memory_and_suggestion_pauses_lapse_together_or_apart() {
        let mut pauses = Pauses::default();
        pauses.start(PauseSpan::Minutes(15), (14, 20), at(START));
        pauses.start_memory(PauseSpan::Minutes(30), (14, 20), at(START));
        assert!(pauses.expire(after_minutes(15)));
        assert!(!pauses.by_user());
        assert!(pauses.memory_paused());
        assert!(pauses.expire(after_minutes(30)));
        assert!(!pauses.memory_paused());
        pauses.start(PauseSpan::Minutes(15), (14, 20), at(START));
        pauses.start_memory(PauseSpan::Minutes(15), (14, 20), at(START));
        assert!(pauses.expire(after_minutes(15)));
        assert!(!pauses.by_user());
        assert!(!pauses.memory_paused());
        assert!(!pauses.expire(after_minutes(16)));
    }

    #[test]
    fn resuming_memory_leaves_suggestion_and_app_pauses_alone_and_the_other_way_round() {
        let config = Config::default();
        let mut pauses = Pauses::default();
        pauses.start(PauseSpan::UntilResumed, (14, 20), at(START));
        assert!(pauses.start_app(&config, "Slack", (14, 20), at(START)));
        pauses.start_memory(PauseSpan::UntilResumed, (14, 20), at(START));
        assert!(pauses.resume_memory());
        assert!(pauses.by_user());
        assert_eq!(pauses.app_until(&config, "Slack"), Some("14:35"));
        pauses.start_memory(PauseSpan::UntilResumed, (14, 20), at(START));
        assert!(pauses.resume());
        assert!(pauses.memory_paused());
        assert_eq!(pauses.app_until(&config, "Slack"), Some("14:35"));
        assert!(pauses.resume_app(&config, "Slack"));
        assert!(pauses.memory_paused());
    }

    #[test]
    fn clock_wraps_past_midnight_and_ignores_whole_days() {
        assert_eq!(clock_after(14, 20, 15), "14:35");
        assert_eq!(clock_after(14, 50, 60), "15:50");
        assert_eq!(clock_after(23, 50, 15), "00:05");
        assert_eq!(clock_after(0, 0, 0), "00:00");
        assert_eq!(clock_after(9, 5, 24 * 60), "09:05");
        assert_eq!(clock_after(99, 99, 7), "03:46");
    }
}
