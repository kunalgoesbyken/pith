use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pith_core::{
    AFTER_CHARS, Config, FieldParts, FieldSnapshot, NearbyCache, Rect, SelectOutcome, Surrounding,
    TextStyle, is_private_title, is_redacted, is_rtl, log_once, only_closers_after, place,
};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Globalization::{GetACP, WideCharToMultiByte};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextRange,
    UIA_EditControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetClassNameW, GetForegroundWindow, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_GETTEXT, WM_GETTEXTLENGTH,
};
use windows::core::{Interface, PCSTR, Result};

use crate::field::caret::{
    after_color, caret_range, caret_rect, collapse_selection, composing, document_range, font,
    gui_thread_info, has_selection, runtime_id, select_before_caret, text_around,
};
use crate::field::engage;
use crate::field::faults::Faults;
use crate::field::language::input_language;
use crate::field::nearby;
use crate::system::instance::blocked_by_rights;
use crate::system::monitor::{monitor_dpi, rect_of, work_areas};
use crate::system::process::{process_name, window_pid, window_title};

#[derive(Clone, Copy, Debug)]
pub enum Source {
    Focused,
    Window(&'static AtomicIsize),
}

const MAX_READ_ERRORS: u32 = 3;
const READ_RETRY_PAUSE: Duration = Duration::from_millis(30);
const SETTLE_READS: u32 = 40;
const SETTLE_PAUSE: Duration = Duration::from_millis(250);

static READABLE_OWN_FIELD: AtomicIsize = AtomicIsize::new(0);

pub fn allow_own_field(field: Option<HWND>) {
    let handle = field.map_or(0, |field| field.0 as isize);
    READABLE_OWN_FIELD.store(handle, Ordering::SeqCst);
}

fn is_readable_own_field(hwnd: HWND) -> bool {
    !hwnd.0.is_null() && hwnd.0 as isize == READABLE_OWN_FIELD.load(Ordering::SeqCst)
}

pub struct Selection {
    pub field_id: u64,
    pub text: String,
    pub done: Box<dyn FnOnce(SelectOutcome) + Send>,
}

pub enum Poke {
    Changed,
    Woke,
    Activity,
    Key(u64),
    Select(Selection),
    Collapse(u64, String),
}

pub type SnapshotCallback = Box<dyn Fn(Option<FieldSnapshot>, Option<u64>) + Send>;

#[derive(Clone)]
pub struct Changes {
    pokes: Sender<Poke>,
    pending: Arc<AtomicBool>,
}

impl Changes {
    pub fn changed(&self) {
        let _ = self.pokes.send(Poke::Changed);
    }

    pub fn woke(&self) {
        let _ = self.pokes.send(Poke::Woke);
    }

    pub fn activity(&self) {
        if !self.pending.swap(true, Ordering::AcqRel) {
            let _ = self.pokes.send(Poke::Activity);
        }
    }
}

#[cfg(test)]
#[test]
fn change_notifications_coalesce_without_losing_key_requests() {
    let (pokes, rx) = channel();
    let changes = Changes {
        pokes: pokes.clone(),
        pending: Arc::new(AtomicBool::new(false)),
    };
    for _ in 0..100 {
        changes.activity();
    }
    changes.changed();
    pokes.send(Poke::Key(4)).unwrap();
    assert!(matches!(rx.try_recv(), Ok(Poke::Activity)));
    assert!(matches!(rx.try_recv(), Ok(Poke::Changed)));
    assert!(matches!(rx.try_recv(), Ok(Poke::Key(4))));
    assert!(rx.try_recv().is_err());
    changes.pending.store(false, Ordering::Release);
    changes.activity();
    assert!(matches!(rx.try_recv(), Ok(Poke::Activity)));
}

pub struct Reader {
    pokes: Sender<Poke>,
    changes: Changes,
    config: Arc<Mutex<Config>>,
}

impl Reader {
    pub fn spawn(source: Source, config: Config, on_snapshot: SnapshotCallback) -> Self {
        Self::spawn_with(source, config, Faults::default(), on_snapshot)
    }

    pub fn spawn_with(
        source: Source,
        config: Config,
        faults: Faults,
        on_snapshot: SnapshotCallback,
    ) -> Self {
        let (pokes, rx) = channel();
        let pending = Arc::new(AtomicBool::new(false));
        let changes = Changes {
            pokes: pokes.clone(),
            pending: pending.clone(),
        };
        let config = Arc::new(Mutex::new(config));
        let shared = config.clone();
        std::thread::Builder::new()
            .name("pith-uia".into())
            .spawn(move || serve(source, &shared, &faults, &pending, rx, on_snapshot))
            .expect("spawn uia thread");
        Self {
            pokes,
            changes,
            config,
        }
    }

    pub fn set_config(&self, config: &Config) {
        if let Ok(mut shared) = self.config.lock() {
            *shared = config.clone();
        }
        self.poke();
    }

    pub fn poke(&self) {
        self.changes.changed();
    }

    pub fn activity(&self) {
        self.changes.activity();
    }

    pub fn request(&self, id: u64) {
        let _ = self.pokes.send(Poke::Key(id));
    }

    pub fn select(&self, selection: Selection) {
        let _ = self.pokes.send(Poke::Select(selection));
    }

    pub fn collapse(&self, field_id: u64, text: String) {
        let _ = self.pokes.send(Poke::Collapse(field_id, text));
    }

    pub fn changes(&self) -> Changes {
        self.changes.clone()
    }
}

pub(crate) fn automation() -> Result<IUIAutomation> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(tuned) = automation.cast::<IUIAutomation2>() {
            let _ = tuned.SetConnectionTimeout(250);
            let _ = tuned.SetTransactionTimeout(250);
        }
        Ok(automation)
    }
}

fn serve(
    source: Source,
    config: &Mutex<Config>,
    faults: &Faults,
    pending: &AtomicBool,
    rx: Receiver<Poke>,
    on_snapshot: SnapshotCallback,
) {
    let automation = match automation() {
        Ok(automation) => automation,
        Err(error) => return pith_core::log(&format!("uia unavailable: {error}")),
    };
    let own_pid = std::process::id();
    let mut last: Option<FieldSnapshot> = None;
    let mut nearby = NearbyCache::default();
    let mut first = true;
    let mut errors = 0;
    let mut settling = 0;
    loop {
        let request = if settling > 0 {
            match rx.recv_timeout(SETTLE_PAUSE) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => {
                    settling -= 1;
                    None
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(request) => Some(request),
                Err(_) => break,
            }
        };
        let mut served = None;
        let mut wanted = request.is_none();
        let mut activity = false;
        for poke in request.into_iter().chain(rx.try_iter()) {
            match poke {
                Poke::Changed => wanted = true,
                Poke::Woke => {
                    wanted = true;
                    settling = SETTLE_READS;
                }
                Poke::Activity => {
                    activity = true;
                    wanted |= last.is_some() || settling > 0;
                }
                Poke::Key(id) => {
                    served = served.max(Some(id));
                    wanted = true;
                }
                Poke::Select(selection) => {
                    select(&automation, source, selection);
                    wanted = true;
                }
                Poke::Collapse(field_id, text) => {
                    collapse(&automation, source, field_id, &text);
                    wanted = true;
                }
            }
        }
        if activity {
            pending.store(false, Ordering::Release);
        }
        if !wanted {
            continue;
        }
        let current = config
            .lock()
            .map(|shared| shared.clone())
            .unwrap_or_default();
        let attempts = if served.is_some() { MAX_READ_ERRORS } else { 1 };
        let mut outcome = Ok(None);
        for attempt in 1..=attempts {
            outcome = if !current.enabled {
                Ok(None)
            } else if served.is_some() && faults.take_failed_read() {
                Err(E_FAIL.into())
            } else {
                read(
                    &automation,
                    source,
                    &current,
                    own_pid,
                    &mut nearby,
                    served.is_some(),
                )
            };
            if outcome.is_ok() {
                break;
            }
            if attempt < attempts {
                std::thread::sleep(READ_RETRY_PAUSE);
            }
        }
        let snapshot = match outcome {
            Ok(snapshot) => {
                errors = 0;
                snapshot
            }
            Err(_) if errors + 1 < MAX_READ_ERRORS && served.is_none() => {
                errors += 1;
                continue;
            }
            Err(error) => {
                log_once(&format!("could not read the focused field: {error}"));
                None
            }
        };
        if snapshot.is_some() {
            settling = 0;
        }
        if first || served.is_some() || snapshot != last {
            first = false;
            last = snapshot.clone();
            on_snapshot(snapshot, served);
        }
    }
}

#[derive(Clone)]
struct Target {
    element: IUIAutomationElement,
    root: HWND,
    foreground: Option<HWND>,
}

const SCI_GETLENGTH: u32 = 2006;
const SCI_GETCURRENTPOS: u32 = 2008;
const SCI_GETANCHOR: u32 = 2009;
const SCI_GETCODEPAGE: u32 = 2137;
const SCI_SETSEL: u32 = 2160;
const SCI_POINTXFROMPOSITION: u32 = 2164;
const SCI_POINTYFROMPOSITION: u32 = 2165;
const SCI_LINEFROMPOSITION: u32 = 2166;
const SCI_TEXTHEIGHT: u32 = 2279;
const MAX_SCINTILLA_TEXT: usize = 1_000_000;
const SCINTILLA_CLASS: &str = "Scintilla";

fn class_name(hwnd: HWND) -> Option<String> {
    let mut name = [0u16; 128];
    let length = unsafe { GetClassNameW(hwnd, &mut name) };
    (length > 0).then(|| String::from_utf16_lossy(&name[..length as usize]))
}

fn scintilla_message(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    let mut result = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            100,
            Some(&mut result),
        )
    };
    (sent.0 != 0).then_some(result as isize)
}

fn focused_scintilla(target: &Target) -> Option<HWND> {
    let info = gui_thread_info(Some(target.root))?;
    (!info.hwndFocus.is_invalid()
        && class_name(info.hwndFocus).as_deref() == Some(SCINTILLA_CLASS))
    .then_some(info.hwndFocus)
}

fn text_from_scintilla(hwnd: HWND, expected_bytes: usize) -> Option<String> {
    if expected_bytes > MAX_SCINTILLA_TEXT {
        return None;
    }
    let length = usize::try_from(scintilla_message(
        hwnd,
        WM_GETTEXTLENGTH,
        0,
        0,
    )?)
    .ok()?;
    if length > MAX_SCINTILLA_TEXT {
        return None;
    }
    let mut buffer = vec![0u16; length.saturating_add(1)];
    let copied = usize::try_from(scintilla_message(
        hwnd,
        WM_GETTEXT,
        buffer.len(),
        buffer.as_mut_ptr() as isize,
    )?)
    .ok()?
    .min(length);
    Some(String::from_utf16_lossy(&buffer[..copied]))
}

fn encoded_char_length(character: char, codepage: u32) -> Option<usize> {
    let mut wide = [0u16; 2];
    let units = character.encode_utf16(&mut wide);
    let count = unsafe {
        WideCharToMultiByte(codepage, 0, units, None, PCSTR::null(), None)
    };
    usize::try_from(count).ok().filter(|count| *count > 0)
}

fn rust_offset_at_position(text: &str, codepage: u32, position: usize) -> Option<usize> {
    let mut encoded = 0usize;
    for (offset, character) in text.char_indices() {
        if encoded == position {
            return Some(offset);
        }
        encoded = encoded.checked_add(encoded_char_length(character, codepage)?)?;
        if encoded > position {
            return None;
        }
    }
    (encoded == position).then_some(text.len())
}

fn encoded_text_length(text: &str, codepage: u32) -> Option<usize> {
    text.chars().try_fold(0usize, |length, character| {
        length.checked_add(encoded_char_length(character, codepage)?)
    })
}

fn scintilla_snapshot(
    target: &Target,
    config: &Config,
    app: Option<String>,
    nearby: &mut NearbyCache,
) -> Option<FieldSnapshot> {
    let hwnd = focused_scintilla(target)?;
    let byte_length = usize::try_from(scintilla_message(hwnd, SCI_GETLENGTH, 0, 0)?).ok()?;
    if byte_length > MAX_SCINTILLA_TEXT {
        log_once("not reading Scintilla: document is larger than the safe text-read limit");
        return None;
    }
    let codepage = usize::try_from(scintilla_message(hwnd, SCI_GETCODEPAGE, 0, 0)?).ok()? as u32;
    let codepage = if codepage == 0 { unsafe { GetACP() } } else { codepage };
    let password = unsafe { target.element.CurrentIsPassword() }
        .map(|value| value.as_bool())
        .unwrap_or(true);
    let redacted = is_redacted(config, app.as_deref(), password);
    let text = if redacted {
        String::new()
    } else {
        let text = text_from_scintilla(hwnd, byte_length)?;
        if encoded_text_length(&text, codepage)? != byte_length {
            log_once("not reading Scintilla: text encoding did not match the editor's character positions");
            return None;
        }
        text
    };
    let position = usize::try_from(scintilla_message(hwnd, SCI_GETCURRENTPOS, 0, 0)?).ok()?;
    let anchor = usize::try_from(scintilla_message(hwnd, SCI_GETANCHOR, 0, 0)?).ok()?;
    let surrounding = if redacted {
        None
    } else {
        let offset = rust_offset_at_position(&text, codepage, position)?;
        let before_all = &text[..offset];
        let before_start = before_all
            .char_indices()
            .rev()
            .nth(config.lookback_chars().saturating_sub(1))
            .map_or(0, |(start, _)| start);
        Some(Surrounding {
            before: before_all[before_start..].to_string(),
            after: text[offset..].chars().take(AFTER_CHARS).collect(),
        })
    };
    let x = i32::try_from(scintilla_message(
        hwnd,
        SCI_POINTXFROMPOSITION,
        0,
        position as isize,
    )?)
    .ok()?;
    let y = i32::try_from(scintilla_message(
        hwnd,
        SCI_POINTYFROMPOSITION,
        0,
        position as isize,
    )?)
    .ok()?;
    let line = usize::try_from(scintilla_message(
        hwnd,
        SCI_LINEFROMPOSITION,
        0,
        position as isize,
    )?)
    .ok()?;
    let height = i32::try_from(scintilla_message(hwnd, SCI_TEXTHEIGHT, line, 0)?)
        .ok()?
        .max(1);
    let mut point = POINT { x, y };
    if !unsafe { ClientToScreen(hwnd, &mut point) }.as_bool() {
        return None;
    }
    let title = window_title(target.root);
    let element_rect = unsafe {
        let mut rect = windows::Win32::Foundation::RECT::default();
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect)
            .ok()
            .map(|()| rect_of(rect))
    };
    nearby.clear();
    log_once("using Scintilla cursor support for focused editor controls");
    Some(FieldSnapshot::from_parts(
        config,
        FieldParts {
            field_id: hwnd.0 as usize as u64,
            app,
            window_title: title.clone(),
            surrounding,
            has_selection: position != anchor,
            is_password: password,
            composing: false,
            private_window: config.uses_memory() && is_private_title(&title),
            language: input_language(target.root),
            placement: place(
                Some(Rect {
                    x: point.x,
                    y: point.y,
                    width: 1,
                    height,
                }),
                element_rect,
                &work_areas(),
            ),
            style: TextStyle::default(),
            after_color: None,
            nearby: Vec::new(),
        },
    ))
}

fn target(automation: &IUIAutomation, source: Source) -> Result<Target> {
    unsafe {
        Ok(match source {
            Source::Focused => {
                let foreground = GetForegroundWindow();
                Target {
                    element: automation.GetFocusedElement()?,
                    root: foreground,
                    foreground: Some(foreground),
                }
            }
            Source::Window(handle) => {
                let hwnd = HWND(handle.load(Ordering::SeqCst) as _);
                Target {
                    element: automation.ElementFromHandle(hwnd)?,
                    root: GetAncestor(hwnd, GA_ROOT),
                    foreground: None,
                }
            }
        })
    }
}

fn text_target(
    automation: &IUIAutomation,
    source: Source,
    mut target: Target,
) -> Result<Option<(Target, IUIAutomationTextRange)>> {
    if let Ok(caret) = caret_range(&target.element) {
        return Ok(Some((target, caret)));
    }
    if !matches!(source, Source::Focused) {
        return Ok(None);
    }
    unsafe {
        let pid = target.element.CurrentProcessId()?;
        let walker = automation.RawViewWalker()?;
        for _ in 0..3 {
            if target.element.CurrentIsPassword()?.as_bool() {
                break;
            }
            let Ok(parent) = walker.GetParentElement(&target.element) else {
                break;
            };
            if parent.CurrentProcessId()? != pid {
                break;
            }
            target.element = parent;
            if target.element.CurrentControlType()? == UIA_EditControlTypeId {
                if !target.element.CurrentIsPassword()?.as_bool()
                    && let Ok(caret) = caret_range(&target.element)
                {
                    return Ok(Some((target, caret)));
                }
                break;
            }
        }
    }
    Ok(None)
}

fn field_target(automation: &IUIAutomation, source: Source, field_id: u64) -> Option<Target> {
    let target = target(automation, source).ok()?;
    let (target, _) = text_target(automation, source, target).ok()??;
    (runtime_id(&target.element) == field_id).then_some(target)
}

fn select(automation: &IUIAutomation, source: Source, selection: Selection) {
    let Selection {
        field_id,
        text,
        done,
    } = selection;
    let outcome = if matches!(source, Source::Focused)
        && let Ok(target) = target(automation, source)
        && let Some(hwnd) = focused_scintilla(&target)
        && hwnd.0 as usize as u64 == field_id
    {
        scintilla_select_before_caret(hwnd, field_id, &text)
    } else {
        field_target(automation, source, field_id).map_or(SelectOutcome::Lost, |target| {
            select_before_caret(&target.element, &text)
        })
    };
    done(outcome);
}

fn collapse(automation: &IUIAutomation, source: Source, field_id: u64, text: &str) {
    if matches!(source, Source::Focused)
        && let Ok(target) = target(automation, source)
        && let Some(hwnd) = focused_scintilla(&target)
        && hwnd.0 as usize as u64 == field_id
    {
        let _ = scintilla_collapse_selection(hwnd, text);
        return;
    }
    if let Some(target) = field_target(automation, source, field_id) {
        let _ = collapse_selection(&target.element, text);
    }
}

fn scintilla_select_before_caret(hwnd: HWND, field_id: u64, text: &str) -> SelectOutcome {
    let Some(position) = scintilla_message(hwnd, SCI_GETCURRENTPOS, 0, 0)
        .and_then(|position| usize::try_from(position).ok())
    else {
        return SelectOutcome::Lost;
    };
    let Some(anchor) = scintilla_message(hwnd, SCI_GETANCHOR, 0, 0)
        .and_then(|anchor| usize::try_from(anchor).ok())
    else {
        return SelectOutcome::Lost;
    };
    if position != anchor {
        return SelectOutcome::Lost;
    }
    let Some(codepage) = scintilla_message(hwnd, SCI_GETCODEPAGE, 0, 0)
        .and_then(|codepage| u32::try_from(codepage).ok())
        .map(|codepage| if codepage == 0 { unsafe { GetACP() } } else { codepage })
    else {
        return SelectOutcome::Lost;
    };
    let Some(byte_count) = encoded_text_length(text, codepage) else {
        return SelectOutcome::Lost;
    };
    if byte_count > position {
        return SelectOutcome::Lost;
    }
    let Some(length) = scintilla_message(hwnd, SCI_GETLENGTH, 0, 0)
        .and_then(|length| usize::try_from(length).ok())
    else {
        return SelectOutcome::Lost;
    };
    let Some(document) = text_from_scintilla(hwnd, length) else {
        return SelectOutcome::Lost;
    };
    let Some(offset) = rust_offset_at_position(&document, codepage, position) else {
        return SelectOutcome::Lost;
    };
    if !document[..offset].ends_with(text) {
        return SelectOutcome::Lost;
    }
    if scintilla_message(hwnd, SCI_SETSEL, position - byte_count, position as isize).is_none() {
        return SelectOutcome::Lost;
    }
    SelectOutcome::Selected {
        field_id,
        text: text.to_string(),
    }
}

fn scintilla_collapse_selection(hwnd: HWND, text: &str) -> Result<()> {
    let position = usize::try_from(scintilla_message(hwnd, SCI_GETCURRENTPOS, 0, 0).unwrap_or(-1))
        .map_err(|_| E_FAIL)?;
    let anchor = usize::try_from(scintilla_message(hwnd, SCI_GETANCHOR, 0, 0).unwrap_or(-1))
        .map_err(|_| E_FAIL)?;
    let Some(codepage) = scintilla_message(hwnd, SCI_GETCODEPAGE, 0, 0)
        .and_then(|codepage| u32::try_from(codepage).ok())
        .map(|codepage| if codepage == 0 { unsafe { GetACP() } } else { codepage })
    else {
        return Err(E_FAIL.into());
    };
    if anchor == position {
        return Err(E_FAIL.into());
    }
    let length = usize::try_from(scintilla_message(hwnd, SCI_GETLENGTH, 0, 0).unwrap_or(-1))
        .map_err(|_| E_FAIL)?;
    let document = text_from_scintilla(hwnd, length).ok_or(E_FAIL)?;
    let start = rust_offset_at_position(&document, codepage, anchor.min(position)).ok_or(E_FAIL)?;
    let end = rust_offset_at_position(&document, codepage, anchor.max(position)).ok_or(E_FAIL)?;
    if &document[start..end] != text {
        return Err(E_FAIL.into());
    }
    scintilla_message(hwnd, SCI_SETSEL, position, position as isize).ok_or(E_FAIL)?;
    Ok(())
}

fn read(
    automation: &IUIAutomation,
    source: Source,
    config: &Config,
    own_pid: u32,
    nearby: &mut NearbyCache,
    requested: bool,
) -> Result<Option<FieldSnapshot>> {
    unsafe {
        if matches!(source, Source::Focused) {
            let foreground = GetForegroundWindow();
            if requested {
                engage::wake(foreground, "requested read");
            } else if !engage::may_read(foreground) {
                return Ok(None);
            }
        }
        let focused = target(automation, source)?;
        let pid = focused.element.CurrentProcessId()? as u32;
        if matches!(source, Source::Focused)
            && pid == own_pid
            && !focused
                .element
                .CurrentNativeWindowHandle()
                .is_ok_and(is_readable_own_field)
        {
            return Ok(None);
        }
        let owner = window_pid(focused.root).unwrap_or(pid);
        let app = process_name(owner);
        let label = app.clone().unwrap_or_else(|| format!("process {owner}"));
        if let Some(reason) = std::iter::once(pid)
            .chain((owner != pid).then_some(owner))
            .find_map(blocked_by_rights)
        {
            log_once(&format!("not reading {label}: {reason}"));
            return Ok(None);
        }
        let text_target = text_target(automation, source, focused.clone())?;
        let Some((
            Target {
                element,
                root,
                foreground,
            },
            caret,
        )) = text_target
        else {
            if matches!(source, Source::Focused)
                && let Some(snapshot) =
                    scintilla_snapshot(&focused, config, app.clone(), nearby)
            {
                return Ok(Some(snapshot));
            }
            log_once(&format!(
                "not reading {label}: the focused control has no text caret in UI Automation (normal while focus is not in a text box)"
            ));
            return Ok(None);
        };
        let is_password = element
            .CurrentIsPassword()
            .map(|b| b.as_bool())
            .unwrap_or(true);
        let field_id = runtime_id(&element);
        let bounds = document_range(&element);
        let redacted = is_redacted(config, app.as_deref(), is_password);
        let surrounding = if redacted {
            None
        } else {
            let lookback = config.lookback_chars();
            let (before, after) = text_around(
                &caret,
                bounds.as_ref(),
                i32::try_from(lookback).unwrap_or(i32::MAX),
                i32::try_from(AFTER_CHARS).unwrap_or(i32::MAX),
            )?;
            Some(Surrounding { before, after })
        };
        let ahead = surrounding
            .as_ref()
            .filter(|text| only_closers_after(&text.after))
            .and_then(|_| after_color(&caret, bounds.as_ref()));
        let title = window_title(root);
        let private_window = config.uses_memory()
            && automation
                .ElementFromHandle(root)
                .and_then(|window| window.CurrentName())
                .is_ok_and(|name| is_private_title(&name.to_string()));
        let own_window = matches!(source, Source::Focused) && pid == own_pid;
        let cues = if redacted || own_window || pid != owner || !config.uses_nearby() {
            nearby.clear();
            Vec::new()
        } else {
            let before_empty = surrounding
                .as_ref()
                .is_none_or(|text| text.before.trim().is_empty());
            let key = (field_id, title.clone());
            nearby
                .fresh(&key, before_empty)
                .unwrap_or_else(|| nearby.store(key, nearby::read(automation, &element, root)))
        };
        let trailing_edge = surrounding
            .as_ref()
            .filter(|text| {
                text.after.is_empty()
                    && app
                        .as_deref()
                        .is_some_and(|name| crate::apps::APPS.same_app(name, "brave"))
            })
            .and_then(|text| text.before.rsplit(['\r', '\n']).next())
            .filter(|line| !line.trim().is_empty())
            .map(is_rtl);
        let caret_area = caret_rect(&caret, bounds.as_ref(), foreground, trailing_edge);
        let style = font(
            &caret,
            bounds.as_ref(),
            monitor_dpi(caret_area.as_ref(), root),
        );
        let element_rect = element.CurrentBoundingRectangle().ok().map(rect_of);
        Ok(Some(FieldSnapshot::from_parts(
            config,
            FieldParts {
                field_id,
                app,
                window_title: title,
                surrounding,
                has_selection: has_selection(&element),
                is_password,
                composing: composing(&element),
                private_window,
                language: input_language(root),
                placement: place(caret_area, element_rect, &work_areas()),
                style,
                after_color: ahead,
                nearby: cues,
            },
        )))
    }
}
