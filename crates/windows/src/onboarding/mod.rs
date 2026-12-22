mod layout;
mod model;
mod step;
mod view;
mod window;

use std::fs;
use std::path::PathBuf;

use pith_core::{KeyAction, Keymap, Reach, log};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, SW_HIDE, SW_SHOWNORMAL, SendMessageW, SetWindowTextW, ShowWindow, WM_SETTEXT,
};
use windows::core::PCWSTR;

use crate::field::reader;
use crate::host::wide::wide;
use crate::overlay::set_capture_exclusion;
use crate::ui;

pub(crate) use layout::KEYS_NOTE;
pub use step::{Event, Step};

const PRACTICE_START: &str =
    "Thank you for your time and consideration. I look forward to hearing from";
const MARKER_CONTENT: &str = "done";

const DONE_ID: usize = 1001;
const STATUS_ID: usize = 1002;
const PROGRESS_ID: usize = 1003;
const HINT_ID: usize = 1004;
const PRACTICE_ID: usize = 1005;
const KEYS_ID: usize = 1006;
const USE_FILE_ID: usize = 1007;
const START_ID: usize = 1008;

#[derive(Clone, Copy)]
pub struct Controls {
    pub window: HWND,
    pub status: HWND,
    pub progress: HWND,
    pub hint: HWND,
    pub practice: HWND,
    pub keys: HWND,
    pub done: HWND,
    pub file: HWND,
    pub start: HWND,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pending,
    Retry,
    UseFile(PathBuf),
    Finished,
    Closed,
}

pub struct Onboarding {
    controls: Controls,
    marker: PathBuf,
    visible: bool,
}

impl Onboarding {
    pub fn create(
        marker: PathBuf,
        visible: bool,
        reach: &Reach,
        keymap: &Keymap,
    ) -> windows::core::Result<Self> {
        let controls = window::create(reach.promise(), keymap)?;
        let onboarding = Self {
            controls,
            marker,
            visible,
        };
        onboarding.render(false);
        if visible {
            onboarding.show();
        }
        Ok(onboarding)
    }

    pub fn offer_start(&mut self, on: bool) {
        window::set_start_choice(self.controls.start, on);
        if model::update(|model| std::mem::replace(&mut model.start_offered, true)) == Some(false) {
            self.render(false);
        }
    }

    pub fn start_choice(&self) -> Option<bool> {
        model::read(|model| model.start_offered)
            .filter(|offered| *offered)
            .map(|_| window::start_choice(self.controls.start))
    }

    pub fn hide_from_capture(&self, hidden: bool) {
        set_capture_exclusion(self.controls.window, hidden);
    }

    pub fn reveal(&mut self) {
        self.visible = true;
        self.show();
    }

    pub fn controls(&self) -> Controls {
        self.controls
    }

    #[doc(hidden)]
    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.controls.window, SW_SHOWNORMAL);
        }
        window::paint_now(self.controls.window);
    }

    #[doc(hidden)]
    pub fn constrain_client(&self, logical_height: i32) {
        window::constrain(self.controls.window, logical_height);
    }

    pub fn step(&self) -> Step {
        model::read(|model| model.step.clone()).unwrap_or(Step::Closed)
    }

    pub fn event(&mut self, event: Event) {
        if let Some(opened_practice) = model::update(|model| model.advance(event)) {
            self.render(opened_practice);
        }
    }

    pub fn suggestion_wanted(&self) -> bool {
        window::take_suggest() && self.step().practice_enabled()
    }

    pub fn tried(&self, action: KeyAction) {
        let practicing = unsafe { GetFocus() } == self.controls.practice;
        if practicing && model::update(|model| model.mark_tried(action)) == Some(true) {
            window::redraw(self.controls.keys);
        }
    }

    pub fn poll(&mut self) -> Outcome {
        if let Some(command) = window::take_command() {
            if command == Event::ChooseFile {
                return self.choose_file();
            }
            let retry = command == Event::Retry && self.step().is_failed();
            self.event(command);
            if retry {
                return Outcome::Retry;
            }
        }
        match self.step() {
            Step::Finished => {
                self.write_marker();
                Outcome::Finished
            }
            Step::Closed => {
                self.write_marker();
                Outcome::Closed
            }
            _ => Outcome::Pending,
        }
    }

    fn choose_file(&self) -> Outcome {
        if !self.step().offers_file() {
            return Outcome::Pending;
        }
        match ui::choose_model_file(self.controls.window) {
            Some(file) => Outcome::UseFile(file),
            None => Outcome::Pending,
        }
    }

    fn write_marker(&self) {
        if let Some(parent) = self.marker.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(error) = fs::write(&self.marker, MARKER_CONTENT) {
            log(&format!("could not save onboarding state: {error}"));
        }
    }

    fn render(&self, opened_practice: bool) {
        let step = self.step();
        let controls = self.controls;
        let status = wide(&step.status());
        let action = wide(step.action_label());
        window::relayout(controls.window);
        unsafe {
            let _ = SetWindowTextW(controls.status, PCWSTR(status.as_ptr()));
            let _ = SetWindowTextW(controls.done, PCWSTR(action.as_ptr()));
            let _ = EnableWindow(controls.practice, step.practice_enabled());
            let _ = EnableWindow(controls.done, step.done_enabled());
        }
        if opened_practice {
            self.start_practice();
        }
        if step.is_over() {
            reader::allow_own_field(None);
            unsafe {
                let _ = ShowWindow(controls.window, SW_HIDE);
            }
        }
    }

    fn start_practice(&self) {
        let text = wide(PRACTICE_START);
        let end = PRACTICE_START.encode_utf16().count();
        unsafe {
            SendMessageW(
                self.controls.practice,
                WM_SETTEXT,
                Some(WPARAM(0)),
                Some(LPARAM(text.as_ptr() as isize)),
            );
            SendMessageW(
                self.controls.practice,
                EM_SETSEL,
                Some(WPARAM(end)),
                Some(LPARAM(end as isize)),
            );
            reader::allow_own_field(Some(self.controls.practice));
            if self.visible {
                let _ = SetFocus(Some(self.controls.practice));
                window::take_suggest();
            }
        }
    }
}

impl Drop for Onboarding {
    fn drop(&mut self) {
        reader::allow_own_field(None);
        unsafe {
            let _ = DestroyWindow(self.controls.window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::layout::build;
    use super::model::Model;
    use super::*;
    use crate::ui::{self, Scale, Theme, force_dark_theme, key_hints};
    use pith_core::{Config, Transfer};
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::GetUpdateRect;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetClientRect, GetWindowRect, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, ShowWindow, WM_DPICHANGED, WM_SETTINGCHANGE,
    };
    use windows::core::{BOOL, w};

    fn marker(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pith-onboarding-{name}-{}", std::process::id()))
    }

    fn frame_width(hwnd: HWND) -> i32 {
        let mut frame = RECT::default();
        unsafe {
            let _ = GetWindowRect(hwnd, &mut frame);
        }
        ui::width(frame)
    }

    #[test]
    fn dpi_and_theme_changes_are_applied_live() {
        let _ui = ui::one_window_at_a_time();
        let window = Onboarding::create(
            marker("live"),
            false,
            &Reach::ThisPc,
            &Config::default().keymap(),
        )
        .unwrap();
        let hwnd = window.controls().window;
        let before = frame_width(hwnd);
        let suggested = RECT::default();
        unsafe {
            SendMessageW(
                hwnd,
                WM_DPICHANGED,
                Some(WPARAM(192 | (192 << 16))),
                Some(LPARAM(&suggested as *const RECT as isize)),
            );
        }
        assert!(frame_width(hwnd) > before * 3 / 2);
        force_dark_theme(Some(true));
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETTINGCHANGE,
                Some(WPARAM(0)),
                Some(LPARAM(w!("ImmersiveColorSet").as_ptr() as isize)),
            );
        }
        assert_eq!(model::read(|model| model.theme), Some(Theme::detect()));
        force_dark_theme(None);
    }

    fn erased_color(hwnd: HWND) -> u32 {
        let buffer = ui::Buffer::new((8, 8)).unwrap();
        let handled = unsafe {
            SendMessageW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::WM_ERASEBKGND,
                Some(WPARAM(buffer.memory.0 as usize)),
                None,
            )
        };
        assert_eq!(handled.0, 1);
        unsafe { windows::Win32::Graphics::Gdi::GetPixel(buffer.memory, 1, 1) }.0
    }

    #[test]
    fn erasing_paints_the_page_colour_and_the_field_colour() {
        let _ui = ui::one_window_at_a_time();
        for dark in [false, true] {
            force_dark_theme(Some(dark));
            let window = Onboarding::create(
                marker("erase"),
                false,
                &Reach::ThisPc,
                &Config::default().keymap(),
            )
            .unwrap();
            let controls = window.controls();
            let palette = Theme::detect().palette;
            assert_eq!(erased_color(controls.window), ui::colorref(palette.page).0);
            assert_eq!(
                erased_color(controls.practice),
                ui::colorref(palette.field).0
            );
            for owner_drawn in [controls.done, controls.status, controls.keys] {
                assert_eq!(erased_color(owner_drawn), ui::colorref(palette.page).0);
            }
        }
        force_dark_theme(None);
    }

    fn pending_area(window: HWND) -> i64 {
        fn area(hwnd: HWND) -> i64 {
            let mut wanted = RECT::default();
            let pending = unsafe { GetUpdateRect(hwnd, Some(&mut wanted), false) }.as_bool();
            if pending {
                i64::from(ui::width(wanted)) * i64::from(ui::height(wanted))
            } else {
                0
            }
        }
        unsafe extern "system" fn add(child: HWND, total: LPARAM) -> BOOL {
            unsafe { *(total.0 as *mut i64) += area(child) };
            BOOL(1)
        }
        let mut total = area(window);
        unsafe {
            let _ = EnumChildWindows(
                Some(window),
                Some(add),
                LPARAM(&mut total as *mut i64 as isize),
            );
        }
        total
    }

    fn progress(done: u64) -> Event {
        Event::Progress(Transfer::new(done, 397_000_000))
    }

    #[test]
    fn a_progress_tick_repaints_the_status_and_the_bar_and_nothing_else() {
        let _ui = ui::one_window_at_a_time();
        let mut window = Onboarding::create(
            marker("tick"),
            false,
            &Reach::ThisPc,
            &Config::default().keymap(),
        )
        .unwrap();
        let controls = window.controls();
        unsafe {
            let _ = SetWindowPos(
                controls.window,
                None,
                -32000,
                -32000,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = ShowWindow(controls.window, SW_SHOWNOACTIVATE);
        }
        let settle = || window::paint_now(controls.window);
        window.event(progress(10_000_000));
        settle();
        assert_eq!(pending_area(controls.window), 0);
        window.event(progress(20_000_000));
        let wanted = pending_area(controls.window);
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(controls.window, &mut client);
        }
        let whole = i64::from(ui::width(client)) * i64::from(ui::height(client));
        assert!(wanted > 0);
        assert!(wanted * 4 < whole, "{wanted} of {whole}");
    }

    const SCREEN_HEIGHT: i32 = 768;
    const TASKBAR_HEIGHT: i32 = 48;

    fn steps() -> [Step; 4] {
        [
            Step::Preparing,
            Step::Downloading(Transfer::new(150_000_000, 397_000_000)),
            Step::Practice,
            Step::Failed("the model could not be downloaded.".into()),
        ]
    }

    #[test]
    fn the_welcome_fits_a_1366x768_screen_at_every_scale() {
        for dpi in [96, 144, 192] {
            let scale = Scale(dpi);
            let limit =
                scale.px(SCREEN_HEIGHT - TASKBAR_HEIGHT) * crate::ui::SCREEN_SHARE_PERCENT / 100;
            for step in steps() {
                let model = Model {
                    theme: Theme::detect(),
                    scale,
                    step: step.clone(),
                    promise: Reach::ThisPc.promise(),
                    hints: key_hints(&Config::default().keymap()),
                    tried: Vec::new(),
                    tab: true,
                    start_offered: true,
                    scroll: 0,
                    limit: i32::MAX,
                    room: 0,
                };
                let natural = build(&model).client;
                let frame = natural.bottom + window::frame_extra(natural, scale);
                assert!(frame <= limit, "{dpi} {step:?}: {frame} > {limit}");
            }
        }
    }

    #[test]
    fn the_layout_stacks_without_overlap_at_every_scale() {
        for dpi in [96, 120, 144, 192] {
            let model = Model {
                theme: Theme::detect(),
                scale: Scale(dpi),
                step: Step::Failed("a long failure message ".repeat(8)),
                promise: Reach::ThisPc.promise(),
                hints: key_hints(&Config::default().keymap()),
                tried: Vec::new(),
                tab: true,
                start_offered: false,
                scroll: 0,
                limit: i32::MAX,
                room: 0,
            };
            let layout = build(&model);
            let stack = [
                layout.title,
                layout.promise,
                layout.status,
                layout.keys,
                layout.note,
                layout.try_label,
                layout.hint,
                layout.field,
                layout.clash,
                layout.rule_footer,
                layout.tray_note,
            ];
            for pair in stack.windows(2) {
                assert!(pair[0].bottom <= pair[1].top, "{dpi}");
            }
            assert_eq!(layout.client.bottom, layout.tray_note.bottom);
            assert!(layout.practice.bottom <= layout.field.bottom);
        }
    }
}
