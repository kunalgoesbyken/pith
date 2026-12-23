use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use pith_core::{Config, Glimpse, RAW_CHARS, log, may_ask, may_look};
use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow};
use windows::core::Result;

use crate::field::engage;
use crate::field::foreground::is_shell;
use crate::field::reader::{Source, automation};
use crate::host::com::Apartment;
use crate::host::process::blocked_by_rights;
use crate::host::process::{process_name, window_pid, window_title};

const TICK: Duration = Duration::from_millis(1000);
const DWELL: Duration = Duration::from_millis(2500);
const REFRESH: Duration = Duration::from_secs(60);
const RETRY: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(1000);
const BUDGET: Duration = Duration::from_millis(400);
const MAX_NODES: usize = 400;
const MAX_DEPTH: usize = 10;
const MAX_SCAN_NODES: usize = 4000;
const MAX_SCAN_DEPTH: usize = 64;

pub type SeenCallback = Box<dyn Fn(Glimpse) + Send>;

pub struct Glance {
    configs: Sender<Config>,
}

impl Glance {
    pub fn spawn(source: Source, on_seen: SeenCallback) -> Self {
        let (configs, rx) = channel();
        if matches!(source, Source::Focused) {
            std::thread::Builder::new()
                .name("pith-glance".into())
                .spawn(move || serve(rx, on_seen))
                .expect("spawn glance thread");
        }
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
    ready: Option<Instant>,
}

impl Watch {
    fn forget(&mut self) {
        *self = Self::default();
    }

    fn due(&mut self, window: isize, title: &str, now: Instant) -> bool {
        if self.window != window || self.title != title {
            *self = Self {
                window,
                title: title.to_string(),
                ready: Some(now + DWELL),
            };
        }
        self.ready.is_some_and(|ready| now >= ready)
    }

    fn rest(&mut self, now: Instant, settled: bool) {
        self.ready = Some(now + if settled { REFRESH } else { RETRY });
    }
}

struct Budget(Instant);

impl Budget {
    fn start() -> Self {
        Self(Instant::now())
    }

    fn spent(&self) -> bool {
        self.0.elapsed() >= BUDGET
    }

    fn check(&self) -> Result<()> {
        if self.spent() {
            Err(E_FAIL.into())
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy)]
struct Rules {
    admit: fn(&Config, &str, &str) -> bool,
    own_pid: Option<u32>,
    reason: &'static str,
}

pub enum Look {
    Refused,
    Withheld,
    Failed,
    Seen(Glimpse),
}

impl Look {
    fn settled(&self) -> bool {
        !matches!(self, Self::Failed)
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
    let _apartment = Apartment::multithreaded().ok();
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
        if !config.uses_recent() && !config.uses_memory() {
            watch.forget();
            continue;
        }
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() || !engage::may_read(window) {
            continue;
        }
        let now = Instant::now();
        let title = window_title(window);
        if !watch.due(window.0 as isize, &title, now) || !quiet() {
            continue;
        }
        let rules = Rules {
            admit: may_look,
            own_pid: Some(own_pid),
            reason: "recent work",
        };
        let look = look(&automation, &config, rules, window, &title);
        watch.rest(now, look.settled());
        let still_here =
            unsafe { GetForegroundWindow() } == window && window_title(window) == title;
        if let Look::Seen(glimpse) = look
            && still_here
        {
            on_seen(glimpse);
        }
    }
}

pub(crate) fn look_now(source: Source, config: &Config, target: Option<isize>) -> (Look, isize) {
    let _apartment = Apartment::multithreaded().ok();
    let Ok(automation) = automation() else {
        return (Look::Failed, 0);
    };
    let (window, own_pid) = match source {
        Source::Focused => (
            target.map_or_else(
                || unsafe { GetForegroundWindow() },
                |target| HWND(target as _),
            ),
            Some(std::process::id()),
        ),
        Source::Window(target) => {
            let field = HWND(target.load(std::sync::atomic::Ordering::SeqCst) as _);
            (unsafe { GetAncestor(field, GA_ROOT) }, None)
        }
    };
    if window.is_invalid() {
        return (Look::Refused, 0);
    }
    engage::wake(window, "ask");
    let rules = Rules {
        admit: may_ask,
        own_pid,
        reason: "ask",
    };
    let seen = look(&automation, config, rules, window, &window_title(window));
    (seen, window.0 as isize)
}

fn look(
    automation: &IUIAutomation,
    config: &Config,
    rules: Rules,
    window: HWND,
    title: &str,
) -> Look {
    let Some(pid) = window_pid(window) else {
        return Look::Refused;
    };
    let Some(app) = process_name(pid) else {
        return Look::Refused;
    };
    if !(rules.admit)(config, &app, title) {
        return Look::Withheld;
    }
    if rules.own_pid == Some(pid) || blocked_by_rights(pid).is_some() || is_shell(window) {
        return Look::Refused;
    }
    let started = Instant::now();
    match read(automation, config, rules.admit, &app, window) {
        Ok(Some(text)) => {
            log(&format!(
                "{}: {} chars, {} ms",
                rules.reason,
                text.chars().count(),
                started.elapsed().as_millis()
            ));
            Look::Seen(Glimpse {
                app,
                title: title.to_string(),
                text,
                at: Instant::now(),
                window: window.0 as isize,
            })
        }
        Ok(None) => Look::Withheld,
        Err(_) => Look::Failed,
    }
}

fn step(found: Result<IUIAutomationElement>) -> Result<Option<IUIAutomationElement>> {
    match found {
        Ok(element) => Ok(Some(element)),
        Err(error) if error.code().is_ok() => Ok(None),
        Err(error) => Err(error),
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

enum Survey {
    Password,
    Clear(Option<IUIAutomationElement>),
}

struct Scan<'a> {
    walker: IUIAutomationTreeWalker,
    request: IUIAutomationCacheRequest,
    budget: &'a Budget,
    nodes: usize,
    document: Option<IUIAutomationElement>,
}

fn survey(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    budget: &Budget,
) -> Result<Survey> {
    unsafe {
        let request = automation.CreateCacheRequest()?;
        for property in [UIA_IsPasswordPropertyId, UIA_ControlTypePropertyId] {
            request.AddProperty(property)?;
        }
        let mut scan = Scan {
            walker: automation.ControlViewWalker()?,
            request,
            budget,
            nodes: 0,
            document: None,
        };
        Ok(if scan.find_password(root, 0)? {
            Survey::Password
        } else {
            Survey::Clear(scan.document)
        })
    }
}

impl Scan<'_> {
    fn find_password(&mut self, parent: &IUIAutomationElement, depth: usize) -> Result<bool> {
        if depth >= MAX_SCAN_DEPTH {
            return Err(E_FAIL.into());
        }
        let mut next = step(unsafe {
            self.walker
                .GetFirstChildElementBuildCache(parent, &self.request)
        })?;
        while let Some(element) = next {
            self.budget.check()?;
            self.nodes += 1;
            if self.nodes > MAX_SCAN_NODES {
                return Err(E_FAIL.into());
            }
            let password = unsafe { element.CachedIsPassword() }
                .map(|password| password.as_bool())
                .unwrap_or(true);
            if password {
                return Ok(true);
            }
            let kind = unsafe { element.CachedControlType() };
            if self.document.is_none() && kind == Ok(UIA_DocumentControlTypeId) {
                self.document = Some(element.clone());
            }
            if kind != Ok(UIA_TextControlTypeId) && self.find_password(&element, depth + 1)? {
                return Ok(true);
            }
            next = step(unsafe {
                self.walker
                    .GetNextSiblingElementBuildCache(&element, &self.request)
            })?;
        }
        Ok(false)
    }
}

fn read(
    automation: &IUIAutomation,
    config: &Config,
    admit: fn(&Config, &str, &str) -> bool,
    app: &str,
    window: HWND,
) -> Result<Option<String>> {
    let budget = Budget::start();
    unsafe {
        let root = automation.ElementFromHandle(window)?;
        let accessible = root.CurrentName()?.display().to_string();
        if !admit(config, app, &accessible) || focused_is_password(automation) {
            return Ok(None);
        }
        let document = match survey(automation, &root, &budget)? {
            Survey::Password => return Ok(None),
            Survey::Clear(document) => document,
        };
        budget.check()?;
        if let Some(text) = document
            .map(|document| visible_document_text(&document, &budget))
            .transpose()?
            .flatten()
        {
            return Ok(Some(text));
        }
        gather_text(automation, &root, &budget)
    }
}

fn visible_document_text(
    document: &IUIAutomationElement,
    budget: &Budget,
) -> Result<Option<String>> {
    unsafe {
        let Ok(pattern) =
            document.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        else {
            return Ok(None);
        };
        let ranges = pattern.GetVisibleRanges()?;
        let mut text = String::new();
        let mut chars = 0;
        for position in 0..ranges.Length()? {
            budget.check()?;
            let left = RAW_CHARS.saturating_sub(chars);
            if left == 0 {
                break;
            }
            let limit = i32::try_from(left).unwrap_or(i32::MAX);
            let piece = ranges
                .GetElement(position)?
                .GetText(limit)?
                .display()
                .to_string();
            chars += piece.chars().count();
            text.push_str(&piece);
            text.push('\n');
        }
        Ok(Some(text))
    }
}

struct Gather<'a> {
    walker: IUIAutomationTreeWalker,
    request: IUIAutomationCacheRequest,
    budget: &'a Budget,
    nodes: usize,
    chars: usize,
    text: String,
    refused: bool,
}

fn gather_text(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    budget: &Budget,
) -> Result<Option<String>> {
    unsafe {
        let request = automation.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_IsOffscreenPropertyId,
            UIA_IsPasswordPropertyId,
        ] {
            request.AddProperty(property)?;
        }
        let mut gather = Gather {
            walker: automation.ControlViewWalker()?,
            request,
            budget,
            nodes: 0,
            chars: 0,
            text: String::new(),
            refused: false,
        };
        gather.visit(root, 0);
        Ok((!gather.refused).then_some(gather.text))
    }
}

impl Gather<'_> {
    fn full(&self) -> bool {
        self.budget.spent() || self.nodes >= MAX_NODES || self.chars >= RAW_CHARS
    }

    fn visit(&mut self, parent: &IUIAutomationElement, depth: usize) {
        let mut next = unsafe {
            self.walker
                .GetFirstChildElementBuildCache(parent, &self.request)
        }
        .ok();
        while let Some(element) = next {
            if self.full() || self.refused {
                return;
            }
            self.nodes += 1;
            self.take(&element, depth);
            next = unsafe {
                self.walker
                    .GetNextSiblingElementBuildCache(&element, &self.request)
            }
            .ok();
        }
    }

    fn take(&mut self, element: &IUIAutomationElement, depth: usize) {
        unsafe {
            if element
                .CachedIsPassword()
                .is_ok_and(|password| password.as_bool())
            {
                self.refused = true;
                return;
            }
            if element
                .CachedIsOffscreen()
                .is_ok_and(|hidden| hidden.as_bool())
            {
                return;
            }
            if element.CachedControlType() == Ok(UIA_TextControlTypeId) {
                let name = element.CachedName().map(|name| name.display().to_string());
                if let Ok(name) = name {
                    self.chars += name.chars().count();
                    self.text.push_str(&name);
                    self.text.push('\n');
                }
            } else if depth + 1 < MAX_DEPTH {
                self.visit(element, depth + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_read_after_the_dwell_again_after_a_minute_and_sooner_after_a_failure() {
        let start = Instant::now();
        let mut watch = Watch::default();
        assert!(!watch.due(1, "Mail", start));
        assert!(!watch.due(1, "Mail", start + DWELL - Duration::from_millis(1)));
        assert!(watch.due(1, "Mail", start + DWELL));
        watch.rest(start + DWELL, false);
        assert!(!watch.due(1, "Mail", start + DWELL + RETRY - Duration::from_millis(1)));
        assert!(watch.due(1, "Mail", start + DWELL + RETRY));
        watch.rest(start + DWELL + RETRY, true);
        assert!(!watch.due(
            1,
            "Mail",
            start + DWELL + RETRY + REFRESH - Duration::from_millis(1)
        ));
        assert!(watch.due(1, "Mail", start + DWELL + RETRY + REFRESH));
        assert!(!watch.due(1, "Mail 2", start + DWELL + RETRY + REFRESH));
        assert!(!watch.due(2, "Mail 2", start + DWELL + RETRY + REFRESH));
    }
}
