use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use pith_core::{Config, Glimpse, RAW_CHARS, log};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::Result;

use crate::field::foreground::is_shell;
use crate::field::reader::automation;
use crate::system::instance::is_elevated;
use crate::system::process::{process_name, window_pid, window_title};

const TICK: Duration = Duration::from_millis(1000);
const DWELL: Duration = Duration::from_millis(2500);
const REFRESH: Duration = Duration::from_secs(60);
const QUIET: Duration = Duration::from_millis(1000);
const MAX_TEXT_ELEMENTS: i32 = 300;

pub type SeenCallback = Box<dyn Fn(Glimpse) + Send>;

pub struct Glance {
    configs: Sender<Config>,
}

impl Glance {
    pub fn spawn(on_seen: SeenCallback) -> Self {
        let (configs, rx) = channel();
        std::thread::Builder::new()
            .name("pith-glance".into())
            .spawn(move || serve(rx, on_seen))
            .expect("spawn glance thread");
        Self { configs }
    }

    pub fn set_config(&self, config: &Config) {
        let _ = self.configs.send(config.clone());
    }
}

#[derive(Default)]
struct Watch {
    window: isize,
    title: String,
    since: Option<Instant>,
    taken: Option<Instant>,
}

impl Watch {
    fn forget(&mut self) {
        *self = Self::default();
    }

    fn due(&mut self, window: HWND, title: &str, now: Instant) -> bool {
        let handle = window.0 as isize;
        if self.window != handle || self.title != title {
            *self = Self {
                window: handle,
                title: title.to_string(),
                since: Some(now),
                taken: None,
            };
        }
        let dwelt = self
            .since
            .is_some_and(|since| now.saturating_duration_since(since) >= DWELL);
        dwelt
            && self
                .taken
                .is_none_or(|taken| now.saturating_duration_since(taken) >= REFRESH)
    }

    fn taken(&mut self, now: Instant) {
        self.taken = Some(now);
    }
}

fn quiet() -> bool {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let known = unsafe { GetLastInputInfo(&mut info) }.as_bool();
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount() };
    known && Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime))) >= QUIET
}

fn serve(configs: Receiver<Config>, on_seen: SeenCallback) {
    let automation = match automation() {
        Ok(automation) => automation,
        Err(error) => return log(&format!("recent work unavailable: {error}")),
    };
    let own_pid = std::process::id();
    let mut config = Config::default();
    let mut watch = Watch::default();
    loop {
        match configs.recv_timeout(TICK) {
            Ok(next) => config = next,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if !config.uses_recent() {
            watch.forget();
            continue;
        }
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() {
            continue;
        }
        let now = Instant::now();
        let title = window_title(window);
        if !watch.due(window, &title, now) || !quiet() {
            continue;
        }
        watch.taken(now);
        let glimpse = look(&automation, &config, own_pid, window, title);
        if let Some(glimpse) = glimpse.filter(|_| unsafe { GetForegroundWindow() } == window) {
            on_seen(glimpse);
        }
    }
}

fn look(
    automation: &IUIAutomation,
    config: &Config,
    own_pid: u32,
    window: HWND,
    title: String,
) -> Option<Glimpse> {
    let pid = window_pid(window)?;
    if pid == own_pid || is_elevated(pid) || is_shell(window) {
        return None;
    }
    let app = process_name(pid)?;
    if config.is_blocked(&app) {
        return None;
    }
    let started = Instant::now();
    let text = read(automation, window).ok().flatten()?;
    log(&format!(
        "recent work: {} chars, {} ms",
        text.chars().count(),
        started.elapsed().as_millis()
    ));
    Some(Glimpse {
        app,
        title,
        text,
        at: Instant::now(),
    })
}

fn has_password(automation: &IUIAutomation, root: &IUIAutomationElement) -> Result<bool> {
    unsafe {
        let condition =
            automation.CreatePropertyCondition(UIA_IsPasswordPropertyId, &VARIANT::from(true))?;
        let found = root.FindAll(TreeScope_Descendants, &condition)?;
        Ok(found.Length()? > 0)
    }
}

fn focused_is_password(automation: &IUIAutomation) -> bool {
    unsafe {
        automation
            .GetFocusedElement()
            .and_then(|element| element.CurrentIsPassword())
            .map(|password| password.as_bool())
            .unwrap_or(true)
    }
}

fn read(automation: &IUIAutomation, window: HWND) -> Result<Option<String>> {
    unsafe {
        let root = automation.ElementFromHandle(window)?;
        if focused_is_password(automation) || has_password(automation, &root)? {
            return Ok(None);
        }
        let text = match visible_document_text(automation, &root)? {
            Some(text) => text,
            None => text_controls(automation, &root)?,
        };
        Ok(Some(text).filter(|text| !text.trim().is_empty()))
    }
}

fn visible_document_text(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
) -> Result<Option<String>> {
    unsafe {
        let kind = VARIANT::from(UIA_DocumentControlTypeId.0);
        let condition = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)?;
        let documents = root.FindAll(TreeScope_Descendants, &condition)?;
        for index in 0..documents.Length()? {
            let document = documents.GetElement(index)?;
            let Ok(pattern) =
                document.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            else {
                continue;
            };
            let ranges = pattern.GetVisibleRanges()?;
            let mut text = String::new();
            for position in 0..ranges.Length()? {
                let left = RAW_CHARS.saturating_sub(text.chars().count());
                if left == 0 {
                    break;
                }
                let limit = i32::try_from(left).unwrap_or(i32::MAX);
                text.push_str(&ranges.GetElement(position)?.GetText(limit)?.to_string());
                text.push('\n');
            }
            if !text.trim().is_empty() {
                return Ok(Some(text));
            }
        }
        Ok(None)
    }
}

fn text_controls(automation: &IUIAutomation, root: &IUIAutomationElement) -> Result<String> {
    unsafe {
        let kind = VARIANT::from(UIA_TextControlTypeId.0);
        let condition = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)?;
        let request = automation.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_IsOffscreenPropertyId,
            UIA_IsPasswordPropertyId,
        ] {
            request.AddProperty(property)?;
        }
        let found = root.FindAllBuildCache(TreeScope_Descendants, &condition, &request)?;
        let mut text = String::new();
        for index in 0..found.Length()?.min(MAX_TEXT_ELEMENTS) {
            let element = found.GetElement(index)?;
            let hidden = element
                .CachedIsOffscreen()
                .is_ok_and(|hidden| hidden.as_bool())
                || element
                    .CachedIsPassword()
                    .is_ok_and(|password| password.as_bool());
            if hidden {
                continue;
            }
            text.push_str(&element.CachedName()?.to_string());
            text.push('\n');
            if text.chars().count() >= RAW_CHARS {
                break;
            }
        }
        Ok(text)
    }
}
