use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

pub const IDLE_TICKS: u32 = 4;
const FOLLOW_FOR: Duration = Duration::from_millis(800);

pub const FOLLOW_EVERY: Duration = Duration::from_millis(100);

fn last_input() -> Option<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe { GetLastInputInfo(&mut info) }
        .as_bool()
        .then_some(info.dwTime)
}

fn pointer() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }
        .ok()
        .map(|()| (point.x, point.y))
}

pub struct Pace {
    input: Option<u32>,
    pointer: Option<(i32, i32)>,
    quiet: u32,
    following_until: Option<Instant>,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            input: None,
            pointer: None,
            quiet: IDLE_TICKS,
            following_until: None,
        }
    }
}

impl Pace {
    pub fn tick(&mut self, idle_ticks: u32) -> bool {
        let input = last_input();
        let pointer = pointer();
        let acted = input.is_none() || input != self.input;
        if acted && pointer == self.pointer {
            self.following_until = Some(Instant::now() + FOLLOW_FOR);
        }
        self.input = input;
        self.pointer = pointer;
        self.quiet = self.quiet.saturating_add(1);
        acted || self.quiet >= idle_ticks
    }

    pub fn read(&mut self) {
        self.quiet = 0;
    }

    pub fn following(&mut self) -> bool {
        match self.following_until {
            Some(until) if Instant::now() < until => true,
            _ => {
                self.following_until = None;
                false
            }
        }
    }
}
