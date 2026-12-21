use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::theme::Theme;
use crate::system::appearance::animations_enabled;

pub const MOTION_TIMER: usize = 0x4D4F_5449;
const FRAME_MS: u32 = 16;
const HOVER_IN_MS: u64 = 120;
const HOVER_OUT_MS: u64 = 160;
const CHECK_MS: u64 = 160;
const CHOICE_MS: u64 = 140;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Hot,
    Check,
    Choice,
}

impl Channel {
    fn length(self, on: bool) -> u64 {
        match (self, on) {
            (Self::Hot, true) => HOVER_IN_MS,
            (Self::Hot, false) => HOVER_OUT_MS,
            (Self::Check, _) => CHECK_MS,
            (Self::Choice, _) => CHOICE_MS,
        }
    }
}

fn level(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

fn ease(progress: f32) -> f32 {
    1.0 - (1.0 - progress).powi(4)
}

#[derive(Clone, Copy, Debug)]
struct Track {
    from: f32,
    to: f32,
    start: u64,
    length: u64,
}

impl Track {
    fn settled(on: bool) -> Self {
        Self {
            from: level(on),
            to: level(on),
            start: 0,
            length: 0,
        }
    }

    fn finished(&self, now: u64) -> bool {
        now.saturating_sub(self.start) >= self.length
    }

    fn value(&self, now: u64) -> f32 {
        if self.finished(now) {
            return self.to;
        }
        let progress = now.saturating_sub(self.start) as f32 / self.length as f32;
        self.from + (self.to - self.from) * ease(progress)
    }

    fn aims_at(&self, on: bool) -> bool {
        self.to == level(on)
    }

    fn aim(&mut self, on: bool, length: u64, now: u64) {
        *self = Self {
            from: self.value(now),
            to: level(on),
            start: now,
            length,
        };
    }
}

#[derive(Clone, Copy, Debug)]
struct Tracks {
    hot: Track,
    on: Track,
}

impl Tracks {
    fn settled(hot: bool, on: bool) -> Self {
        Self {
            hot: Track::settled(hot),
            on: Track::settled(on),
        }
    }

    fn channel(&mut self, channel: Channel) -> &mut Track {
        match channel {
            Channel::Hot => &mut self.hot,
            Channel::Check | Channel::Choice => &mut self.on,
        }
    }

    fn finished(&self, now: u64) -> bool {
        self.hot.finished(now) && self.on.finished(now)
    }
}

#[derive(Default)]
struct Motion {
    enabled: bool,
    owners: Vec<isize>,
    timer: bool,
    tracks: HashMap<isize, Tracks>,
    active: HashSet<isize>,
}

impl Motion {
    fn start_timer(&mut self) {
        if self.timer {
            return;
        }
        self.timer = true;
        if let Some(owner) = self.owners.first() {
            unsafe {
                SetTimer(Some(HWND(*owner as _)), MOTION_TIMER, FRAME_MS, None);
            }
        }
    }

    fn stop_timer(&mut self) {
        if !self.timer {
            return;
        }
        self.timer = false;
        if let Some(owner) = self.owners.first() {
            unsafe {
                let _ = KillTimer(Some(HWND(*owner as _)), MOTION_TIMER);
            }
        }
    }

    fn stop_when_idle(&mut self) {
        if self.active.is_empty() {
            self.stop_timer();
        }
    }

    fn clear(&mut self) {
        self.tracks.clear();
        self.active.clear();
        self.stop_timer();
    }
}

thread_local! {
    static MOTION: RefCell<Motion> = RefCell::new(Motion::default());
    static CLOCK: Cell<fn() -> u64> = const { Cell::new(wall_clock) };
    static ORIGIN: Instant = Instant::now();
}

fn wall_clock() -> u64 {
    ORIGIN.with(|origin| origin.elapsed().as_millis() as u64)
}

fn now() -> u64 {
    CLOCK.with(Cell::get)()
}

#[cfg(test)]
fn use_clock(clock: fn() -> u64) {
    CLOCK.with(|cell| cell.set(clock));
}

fn key(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

pub fn attach(owner: HWND) {
    MOTION.with_borrow_mut(|motion| {
        motion.clear();
        if !motion.owners.contains(&key(owner)) {
            motion.owners.push(key(owner));
        }
    });
}

pub fn detach(owner: HWND) {
    MOTION.with_borrow_mut(|motion| {
        motion.clear();
        motion.owners.retain(|attached| *attached != key(owner));
        if motion.owners.is_empty() {
            motion.enabled = false;
        }
    });
}

pub fn follow(theme: &Theme) {
    set_enabled(animations_enabled() && !theme.is_contrast());
}

pub fn set_enabled(enabled: bool) {
    MOTION.with_borrow_mut(|motion| {
        if motion.enabled != enabled {
            motion.clear();
        }
        motion.enabled = enabled;
    });
}

pub fn phase(hwnd: HWND, hot: bool, on: bool) -> (f32, f32) {
    MOTION.with_borrow_mut(|motion| {
        if !motion.enabled {
            return (level(hot), level(on));
        }
        let now = now();
        let tracks = motion
            .tracks
            .entry(key(hwnd))
            .or_insert_with(|| Tracks::settled(hot, on));
        if !tracks.hot.aims_at(hot) {
            tracks.hot = Track::settled(hot);
        }
        if !tracks.on.aims_at(on) {
            tracks.on = Track::settled(on);
        }
        (tracks.hot.value(now), tracks.on.value(now))
    })
}

pub fn retarget(hwnd: HWND, channel: Channel, value: bool) {
    MOTION.with_borrow_mut(|motion| {
        if !motion.enabled {
            return;
        }
        let now = now();
        let key = key(hwnd);
        let Some(tracks) = motion.tracks.get_mut(&key) else {
            let mut tracks = Tracks::settled(false, false);
            *tracks.channel(channel) = Track::settled(value);
            motion.tracks.insert(key, tracks);
            return;
        };
        let track = tracks.channel(channel);
        if track.aims_at(value) {
            return;
        }
        track.aim(value, channel.length(value), now);
        motion.active.insert(key);
        motion.start_timer();
    });
}

pub fn tick() {
    let repaint: Vec<isize> = MOTION.with_borrow_mut(|motion| {
        let now = now();
        let repaint: Vec<isize> = motion.active.iter().copied().collect();
        let tracks = &motion.tracks;
        motion
            .active
            .retain(|key| tracks.get(key).is_some_and(|tracks| !tracks.finished(now)));
        motion.stop_when_idle();
        repaint
    });
    for key in repaint {
        unsafe {
            let _ = InvalidateRect(Some(HWND(key as _)), None, false);
        }
    }
}

pub fn forget(hwnd: HWND) {
    MOTION.with_borrow_mut(|motion| {
        let key = key(hwnd);
        motion.tracks.remove(&key);
        motion.active.remove(&key);
        motion.stop_when_idle();
    });
}

pub fn reset() {
    MOTION.with_borrow_mut(Motion::clear);
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        static TICKS: Cell<u64> = const { Cell::new(0) };
    }

    const BUTTON: HWND = HWND(0x7001 as _);
    const OTHER: HWND = HWND(0x7002 as _);

    fn manual() -> u64 {
        TICKS.with(Cell::get)
    }

    fn at(milliseconds: u64) {
        TICKS.with(|ticks| ticks.set(milliseconds));
    }

    fn running() -> bool {
        MOTION.with_borrow(|motion| motion.timer)
    }

    fn animating() -> usize {
        MOTION.with_borrow(|motion| motion.active.len())
    }

    fn tracked() -> usize {
        MOTION.with_borrow(|motion| motion.tracks.len())
    }

    fn start() {
        use_clock(manual);
        at(0);
        set_enabled(true);
    }

    fn seen(hwnd: HWND) {
        phase(hwnd, false, false);
    }

    fn near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "{actual} is not {expected}"
        );
    }

    #[test]
    fn a_window_seen_for_the_first_time_shows_its_targets() {
        start();
        assert_eq!(phase(BUTTON, true, true), (1.0, 1.0));
        assert_eq!(animating(), 0);
        assert!(!running());
    }

    #[test]
    fn hover_in_is_eased_out_over_120_ms() {
        start();
        seen(BUTTON);
        retarget(BUTTON, Channel::Hot, true);
        assert!(running());
        at(60);
        near(phase(BUTTON, true, false).0, 0.9375);
        at(120);
        assert_eq!(phase(BUTTON, true, false), (1.0, 0.0));
    }

    #[test]
    fn hover_out_takes_160_ms() {
        start();
        phase(BUTTON, true, false);
        retarget(BUTTON, Channel::Hot, false);
        at(80);
        near(phase(BUTTON, false, false).0, 0.0625);
        at(150);
        assert!(phase(BUTTON, false, false).0 > 0.0);
        at(160);
        assert_eq!(phase(BUTTON, false, false).0, 0.0);
    }

    #[test]
    fn toggles_take_160_ms_and_selections_140() {
        start();
        seen(BUTTON);
        seen(OTHER);
        retarget(BUTTON, Channel::Check, true);
        retarget(OTHER, Channel::Choice, true);
        at(140);
        assert_eq!(phase(OTHER, false, true).1, 1.0);
        assert!(phase(BUTTON, false, true).1 < 1.0);
        at(160);
        assert_eq!(phase(BUTTON, false, true).1, 1.0);
    }

    #[test]
    fn reversing_midway_starts_from_where_it_is() {
        start();
        seen(BUTTON);
        retarget(BUTTON, Channel::Check, true);
        at(80);
        let there = phase(BUTTON, false, true).1;
        retarget(BUTTON, Channel::Check, false);
        near(phase(BUTTON, false, false).1, there);
        at(160);
        assert!(phase(BUTTON, false, false).1 < there);
    }

    #[test]
    fn a_window_retargeted_before_it_was_drawn_does_not_animate() {
        start();
        retarget(BUTTON, Channel::Check, true);
        assert_eq!(phase(BUTTON, false, true), (0.0, 1.0));
        assert_eq!(animating(), 0);
        assert!(!running());
    }

    #[test]
    fn retargeting_to_the_same_value_changes_nothing() {
        start();
        seen(BUTTON);
        retarget(BUTTON, Channel::Hot, false);
        retarget(BUTTON, Channel::Check, false);
        assert_eq!(animating(), 0);
        assert!(!running());
    }

    #[test]
    fn finished_tracks_are_dropped_and_the_timer_stops() {
        start();
        seen(BUTTON);
        retarget(BUTTON, Channel::Hot, true);
        at(50);
        tick();
        assert_eq!(animating(), 1);
        assert!(running());
        at(200);
        tick();
        assert_eq!(animating(), 0);
        assert!(!running());
    }

    #[test]
    fn one_timer_serves_every_animating_window() {
        start();
        seen(BUTTON);
        seen(OTHER);
        retarget(BUTTON, Channel::Hot, true);
        retarget(OTHER, Channel::Hot, true);
        assert_eq!(animating(), 2);
        at(130);
        forget(BUTTON);
        assert!(running());
        tick();
        assert!(!running());
    }

    #[test]
    fn nothing_animates_while_animations_are_disabled() {
        start();
        set_enabled(false);
        retarget(BUTTON, Channel::Hot, true);
        assert_eq!(phase(BUTTON, true, true), (1.0, 1.0));
        assert_eq!(phase(BUTTON, false, false), (0.0, 0.0));
        assert_eq!(tracked(), 0);
        assert!(!running());
    }

    #[test]
    fn disabling_animations_midway_settles_everything() {
        start();
        seen(BUTTON);
        retarget(BUTTON, Channel::Hot, true);
        set_enabled(false);
        assert_eq!(phase(BUTTON, true, false), (1.0, 0.0));
        assert_eq!(animating(), 0);
        assert!(!running());
    }

    #[test]
    fn forgetting_a_window_makes_the_next_draw_a_first_sight() {
        start();
        seen(BUTTON);
        retarget(BUTTON, Channel::Hot, true);
        forget(BUTTON);
        assert_eq!(animating(), 0);
        assert!(!running());
        assert_eq!(tracked(), 0);
        assert_eq!(phase(BUTTON, true, false), (1.0, 0.0));
    }

    #[test]
    fn reset_settles_every_window() {
        start();
        seen(BUTTON);
        seen(OTHER);
        retarget(BUTTON, Channel::Hot, true);
        reset();
        assert_eq!(tracked(), 0);
        assert!(!running());
        assert_eq!(phase(BUTTON, true, false), (1.0, 0.0));
    }

    #[test]
    fn a_draw_that_disagrees_with_the_track_shows_its_own_target() {
        start();
        seen(BUTTON);
        retarget(BUTTON, Channel::Hot, true);
        at(10);
        assert_eq!(phase(BUTTON, false, false), (0.0, 0.0));
    }
}
