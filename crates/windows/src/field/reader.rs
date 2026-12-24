use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pith_core::{
    AFTER_CHARS, Config, FieldParts, FieldSnapshot, NearbyCache, Rect, SelectOutcome, Surrounding,
    TextStyle, is_redacted, is_rtl, log_app, log_once, only_closers_after, place,
};
use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextRange,
    UIA_EditControlTypeId, UIA_TextEditPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow};
use windows::core::{Interface, Result};

use crate::apps::reports_caret_at_line_start;
use crate::field::caret::{
    after_color, caret_probe, caret_range, caret_rect, collapse_selection, composing,
    document_range, font, has_selection, runtime_id, select_before_caret, text_around,
};
use crate::field::engage;
use crate::field::faults::Faults;
use crate::field::language::input_language;
use crate::field::nearby;
use crate::field::pace::{FOLLOW_EVERY, Pace};
use crate::field::scintilla;
use crate::field::shape::{self, Shape};
use crate::host::com::Apartment;
use crate::host::monitor::{monitor_dpi, rect_of, work_areas};
use crate::host::process::blocked_by_rights;
use crate::host::process::{process_name, window_pid, window_title};

#[derive(Clone, Copy, Debug)]
pub enum Source {
    Focused,
    Window(&'static AtomicIsize),
}

const MAX_READ_ERRORS: u32 = 3;
const READ_RETRY_PAUSE: Duration = Duration::from_millis(30);
const SETTLE_READS: u32 = 40;
const SETTLE_PAUSE: Duration = Duration::from_millis(250);
const MOVES_FRESH: Duration = Duration::from_secs(2);
const MOVE_GAP: Duration = Duration::from_millis(40);
const STYLE_FRESH: Duration = Duration::from_secs(2);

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
    Tick,
    Moved,
    Left,
    Key(u64),
    Select(Selection),
    Collapse(u64, String),
}

pub type SnapshotCallback = Box<dyn Fn(Option<FieldSnapshot>, Option<u64>) + Send>;

#[derive(Default)]
struct Flags {
    activity: AtomicBool,
    tick: AtomicBool,
    moved: AtomicBool,
    left: AtomicU64,
    blocked: AtomicBool,
    unreadable: AtomicBool,
    caret_moves: AtomicU32,
}

#[derive(Clone)]
pub struct Changes {
    pokes: Sender<Poke>,
    flags: Arc<Flags>,
}

impl Changes {
    fn coalesced(&self, flag: &AtomicBool, poke: Poke) {
        if !flag.swap(true, Ordering::AcqRel) {
            let _ = self.pokes.send(poke);
        }
    }

    pub fn changed(&self) {
        let _ = self.pokes.send(Poke::Changed);
    }

    pub fn woke(&self) {
        let _ = self.pokes.send(Poke::Woke);
    }

    pub fn activity(&self) {
        self.coalesced(&self.flags.activity, Poke::Activity);
    }

    pub fn caret_moved(&self) {
        self.flags.caret_moves.fetch_add(1, Ordering::AcqRel);
    }

    pub fn tick(&self) {
        self.coalesced(&self.flags.tick, Poke::Tick);
    }

    pub fn moved(&self) {
        self.coalesced(&self.flags.moved, Poke::Moved);
    }

    pub fn left(&self) {
        self.flags.left.fetch_add(1, Ordering::SeqCst);
        let _ = self.pokes.send(Poke::Left);
    }
}

#[cfg(test)]
#[test]
fn change_notifications_coalesce_without_losing_key_requests() {
    let (pokes, rx) = channel();
    let changes = Changes {
        pokes: pokes.clone(),
        flags: Arc::new(Flags::default()),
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
    changes.flags.activity.store(false, Ordering::Release);
    changes.activity();
    assert!(matches!(rx.try_recv(), Ok(Poke::Activity)));
}

pub struct Reader {
    pokes: Sender<Poke>,
    changes: Changes,
    config: Arc<Mutex<Config>>,
    read_ms: Arc<AtomicU64>,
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
        let changes = Changes {
            pokes: pokes.clone(),
            flags: Arc::new(Flags::default()),
        };
        let config = Arc::new(Mutex::new(config));
        let shared = config.clone();
        let flags = changes.flags.clone();
        let read_ms = Arc::new(AtomicU64::new(0));
        let timing = read_ms.clone();
        std::thread::Builder::new()
            .name("pith-uia".into())
            .spawn(move || serve(source, &shared, &faults, &flags, &timing, rx, on_snapshot))
            .expect("spawn uia thread");
        Self {
            pokes,
            changes,
            config,
            read_ms,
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

    pub fn tick(&self) {
        self.changes.tick();
    }

    pub fn blocked(&self) -> bool {
        self.changes.flags.blocked.load(Ordering::Acquire)
    }

    pub fn unreadable(&self) -> bool {
        self.changes.flags.unreadable.load(Ordering::Acquire)
    }

    pub fn read_ms(&self) -> u64 {
        self.read_ms.load(Ordering::Relaxed)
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
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(tuned) = automation.cast::<IUIAutomation2>() {
            let _ = tuned.SetConnectionTimeout(250);
            let _ = tuned.SetTransactionTimeout(250);
        }
        Ok(automation)
    }
}

struct Held<'a> {
    moves: Moves<'a>,
    nearby: NearbyCache,
    style: Option<Styled>,
    shape: Option<Shaped>,
    blocked: bool,
    unreadable: bool,
}

struct Moves<'a> {
    total: &'a AtomicU32,
    counted: u32,
    earlier: u32,
    earlier_at: Instant,
}

impl<'a> Moves<'a> {
    fn new(total: &'a AtomicU32) -> Self {
        let now = total.load(Ordering::Acquire);
        Self {
            total,
            counted: now,
            earlier: now,
            earlier_at: Instant::now(),
        }
    }

    fn take(&mut self, told: bool) -> u32 {
        let now = self.total.load(Ordering::Acquire);
        let moved = now.wrapping_sub(self.counted);
        if told {
            self.counted = now;
        } else if self.earlier_at.elapsed() >= MOVES_FRESH {
            self.counted = self.earlier;
        } else {
            return moved;
        }
        self.earlier = now;
        self.earlier_at = Instant::now();
        moved
    }
}

struct Shaped {
    field_id: u64,
    shape: Shape,
    at: Instant,
}

#[derive(PartialEq)]
struct StyleKey {
    field_id: u64,
    dpi: u32,
    text: Option<(String, String)>,
}

struct Styled {
    key: StyleKey,
    style: TextStyle,
    at: Instant,
}

impl<'a> Held<'a> {
    fn new(caret_moves: &'a AtomicU32) -> Self {
        Self {
            moves: Moves::new(caret_moves),
            nearby: NearbyCache::default(),
            style: None,
            shape: None,
            blocked: false,
            unreadable: false,
        }
    }

    fn shape(&mut self, field_id: u64, read: impl FnOnce() -> Shape) -> Shape {
        if let Some(held) = self
            .shape
            .as_ref()
            .filter(|held| held.field_id == field_id && held.at.elapsed() < STYLE_FRESH)
        {
            return held.shape;
        }
        let shape = read();
        self.shape = Some(Shaped {
            field_id,
            shape,
            at: Instant::now(),
        });
        shape
    }

    fn style(
        &mut self,
        key: StyleKey,
        requested: bool,
        read: impl FnOnce() -> TextStyle,
    ) -> TextStyle {
        if !requested
            && let Some(held) = self
                .style
                .as_ref()
                .filter(|held| held.key == key && held.at.elapsed() < STYLE_FRESH)
        {
            return held.style.clone();
        }
        let style = read();
        self.style = Some(Styled {
            key,
            style: style.clone(),
            at: Instant::now(),
        });
        style
    }
}

fn placement_probe(automation: &IUIAutomation, source: Source) -> Option<Rect> {
    if matches!(source, Source::Focused) && !engage::may_read(unsafe { GetForegroundWindow() }) {
        return None;
    }
    let target = target(automation, source).ok()?;
    let Located::Text(_, caret) = text_target(automation, source, target).ok()? else {
        return None;
    };
    caret_probe(&caret)
}

fn placement_moved(
    automation: &IUIAutomation,
    source: Source,
    baseline: &mut Option<Rect>,
) -> bool {
    let probe = placement_probe(automation, source);
    let moved = probe != *baseline;
    *baseline = probe;
    moved
}

fn serve(
    source: Source,
    config: &Mutex<Config>,
    faults: &Faults,
    flags: &Flags,
    read_ms: &AtomicU64,
    rx: Receiver<Poke>,
    on_snapshot: SnapshotCallback,
) {
    let _apartment = Apartment::multithreaded().ok();
    let automation = match automation() {
        Ok(automation) => automation,
        Err(error) => return pith_core::log(&format!("uia unavailable: {error}")),
    };
    let own_pid = std::process::id();
    let mut last: Option<FieldSnapshot> = None;
    let mut held = Held::new(&flags.caret_moves);
    let mut pace = Pace::default();
    let mut baseline: Option<Rect> = None;
    let mut follow_at = Instant::now();
    let mut first = true;
    let mut errors = 0;
    let mut settling = 0;
    loop {
        let started = Instant::now();
        let settle_end = (settling > 0).then(|| started + SETTLE_PAUSE);
        let follow_end = pace.following().then_some(follow_at);
        let request = match settle_end.into_iter().chain(follow_end).min() {
            Some(end) => match rx.recv_timeout(end.saturating_duration_since(started)) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(request) => Some(request),
                Err(_) => break,
            },
        };
        let mut served = None;
        let mut wanted = false;
        let mut ticked = false;
        if request.is_none() {
            let now = Instant::now();
            if settle_end.is_some_and(|end| now >= end) {
                settling -= 1;
                wanted = true;
            }
            if follow_end.is_some_and(|end| now >= end) {
                follow_at = now + FOLLOW_EVERY;
                wanted |= placement_moved(&automation, source, &mut baseline);
            }
        }
        if matches!(request, Some(Poke::Moved)) {
            std::thread::sleep(MOVE_GAP);
        }
        for poke in request.into_iter().chain(rx.try_iter()) {
            match poke {
                Poke::Changed => wanted = true,
                Poke::Woke => {
                    wanted = true;
                    settling = SETTLE_READS;
                }
                Poke::Activity => {
                    flags.activity.store(false, Ordering::Release);
                    wanted |= last.is_some() || settling > 0;
                }
                Poke::Tick => ticked = true,
                Poke::Moved => {
                    flags.moved.store(false, Ordering::Release);
                    wanted |= last.is_some() || settling > 0;
                }
                Poke::Left => {
                    last = None;
                    wanted = true;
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
        if ticked {
            flags.tick.store(false, Ordering::Release);
            if (last.is_some() || settling > 0) && pace.tick(faults.idle_ticks()) {
                wanted = true;
            }
        }
        if !wanted {
            continue;
        }
        let current = config
            .lock()
            .map(|shared| shared.clone())
            .unwrap_or_default();
        let epoch = flags.left.load(Ordering::SeqCst);
        let attempts = if served.is_some() { MAX_READ_ERRORS } else { 1 };
        let mut outcome = Ok(None);
        let started = Instant::now();
        for attempt in 1..=attempts {
            faults.counted_read();
            held.blocked = false;
            held.unreadable = false;
            outcome = if !current.enabled {
                Ok(None)
            } else if faults.take_lost_read() || (served.is_some() && faults.take_failed_read()) {
                Err(E_FAIL.into())
            } else {
                faults.pause_read();
                read(
                    &automation,
                    source,
                    &current,
                    own_pid,
                    &mut held,
                    faults,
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
        pace.read();
        if pace.following() {
            baseline = placement_probe(&automation, source);
        }
        let failed = outcome.is_err();
        let snapshot = match outcome {
            Ok(snapshot) => {
                read_ms.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
                errors = 0;
                snapshot
            }
            Err(_) if errors + 1 < MAX_READ_ERRORS && served.is_none() => {
                if errors == 0 {
                    settling = SETTLE_READS;
                }
                errors += 1;
                continue;
            }
            Err(error) => {
                log_once(&format!("could not read the focused field: {error}"));
                None
            }
        };
        if served.is_none() && flags.left.load(Ordering::SeqCst) != epoch {
            continue;
        }
        if snapshot.is_some() {
            settling = 0;
        } else if last.is_some() && current.enabled {
            settling = SETTLE_READS;
        }
        let verdict_changed = (flags.blocked.swap(held.blocked, Ordering::AcqRel) != held.blocked)
            | (flags.unreadable.swap(held.unreadable, Ordering::AcqRel) != held.unreadable);
        let tell = first || served.is_some() || verdict_changed || snapshot != last;
        let caret_moves = if failed { 0 } else { held.moves.take(tell) };
        if tell {
            first = false;
            last = snapshot.clone();
            let snapshot = snapshot.map(|field| FieldSnapshot {
                caret_moves,
                ..field
            });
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

fn scintilla_snapshot(
    target: &Target,
    config: &Config,
    app: Option<String>,
    nearby: &mut NearbyCache,
) -> Option<FieldSnapshot> {
    let hwnd = scintilla::focused(target.root)?;
    let caret = scintilla::caret(hwnd)?;
    let is_password = unsafe { target.element.CurrentIsPassword() }
        .map(|value| value.as_bool())
        .unwrap_or(true);
    let surrounding = if is_redacted(config, app.as_deref(), is_password) {
        None
    } else {
        let document = scintilla::Document::read(hwnd, &caret)?;
        let text = document.text();
        let offset = document.offset(caret.position)?;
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
    let caret_area = scintilla::caret_rect(hwnd, caret.position)?;
    let title = window_title(target.root);
    nearby.clear();
    log_once("using Scintilla cursor support for focused editor controls");
    let mut snapshot = FieldSnapshot::from_parts(
        config,
        FieldParts {
            field_id: scintilla::field_id(hwnd),
            app,
            window_title: title.clone(),
            surrounding,
            has_selection: caret.position != caret.anchor,
            is_password,
            composing: false,
            private_window: config.watches_private_windows() && config.is_private_window(&title),
            language: input_language(target.root),
            placement: place(Some(caret_area), scintilla::bounds(hwnd), &work_areas()),
            style: TextStyle::default(),
            after_color: None,
            nearby: Vec::new(),
        },
    );
    snapshot.bounds = scintilla::bounds(hwnd);
    Some(snapshot)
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

enum Located {
    Text(Target, IUIAutomationTextRange),
    Unreadable { editable: bool },
}

fn takes_text(element: &IUIAutomationElement) -> bool {
    unsafe {
        !element
            .CurrentIsPassword()
            .is_ok_and(|password| password.as_bool())
            && (element
                .CurrentControlType()
                .is_ok_and(|kind| kind == UIA_EditControlTypeId)
                || element.GetCurrentPattern(UIA_TextEditPatternId).is_ok())
    }
}

fn text_target(automation: &IUIAutomation, source: Source, mut target: Target) -> Result<Located> {
    if let Ok(caret) = caret_range(&target.element) {
        return Ok(Located::Text(target, caret));
    }
    let mut editable = takes_text(&target.element);
    if !matches!(source, Source::Focused) {
        return Ok(Located::Unreadable { editable });
    }
    unsafe {
        let pid = target.element.CurrentProcessId()?;
        let walker = automation.RawViewWalker()?;
        for _ in 0..3 {
            if target.element.CurrentIsPassword()?.as_bool() {
                editable = false;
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
                if !target.element.CurrentIsPassword()?.as_bool() {
                    if let Ok(caret) = caret_range(&target.element) {
                        return Ok(Located::Text(target, caret));
                    }
                    editable = true;
                }
                break;
            }
        }
    }
    Ok(Located::Unreadable { editable })
}

fn field_target(automation: &IUIAutomation, source: Source, field_id: u64) -> Option<Target> {
    let target = target(automation, source).ok()?;
    let Located::Text(target, _) = text_target(automation, source, target).ok()? else {
        return None;
    };
    (runtime_id(&target.element) == field_id).then_some(target)
}

fn focused_editor(automation: &IUIAutomation, source: Source, field_id: u64) -> Option<HWND> {
    if !matches!(source, Source::Focused) {
        return None;
    }
    let root = target(automation, source).ok()?.root;
    scintilla::focused(root).filter(|editor| scintilla::field_id(*editor) == field_id)
}

fn select(automation: &IUIAutomation, source: Source, selection: Selection) {
    let Selection {
        field_id,
        text,
        done,
    } = selection;
    let outcome = if let Some(target) = field_target(automation, source, field_id) {
        select_before_caret(&target.element, &text)
    } else if let Some(editor) = focused_editor(automation, source, field_id)
        && scintilla::select_before_caret(editor, &text).is_some()
    {
        SelectOutcome::Selected { field_id, text }
    } else {
        SelectOutcome::Lost
    };
    done(outcome);
}

fn collapse(automation: &IUIAutomation, source: Source, field_id: u64, text: &str) {
    if let Some(target) = field_target(automation, source, field_id) {
        let _ = collapse_selection(&target.element, text);
    } else if let Some(editor) = focused_editor(automation, source, field_id) {
        let _ = scintilla::collapse_selection(editor, text);
    }
}

fn read(
    automation: &IUIAutomation,
    source: Source,
    config: &Config,
    own_pid: u32,
    held: &mut Held,
    faults: &Faults,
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
        let blocked = if faults.elevated() {
            Some("it runs with higher rights than Pith (simulated)".to_string())
        } else {
            std::iter::once(pid)
                .chain((owner != pid).then_some(owner))
                .find_map(blocked_by_rights)
        };
        if let Some(reason) = blocked {
            held.blocked = true;
            log_app(&format!("not reading {label}: {reason}"));
            return Ok(None);
        }
        let (
            Target {
                element,
                root,
                foreground,
            },
            caret,
        ) = match text_target(automation, source, focused.clone())? {
            Located::Text(target, caret) => (target, caret),
            Located::Unreadable { editable } => {
                if matches!(source, Source::Focused)
                    && let Some(snapshot) =
                        scintilla_snapshot(&focused, config, app.clone(), &mut held.nearby)
                {
                    return Ok(Some(snapshot));
                }
                held.unreadable = editable && matches!(source, Source::Focused);
                if editable {
                    log_app(&format!(
                        "not reading {label}: its text box gives Pith no text or caret through UI Automation"
                    ));
                } else {
                    log_app(&format!(
                        "not reading {label}: the focused control has no text caret in UI Automation (normal while focus is not in a text box)"
                    ));
                }
                return Ok(None);
            }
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
        let private_window = config.watches_private_windows()
            && (config.is_private_window(&title)
                || automation
                    .ElementFromHandle(root)
                    .and_then(|window| window.CurrentName())
                    .is_ok_and(|name| config.is_private_window(&name.display().to_string())));
        let own_window = matches!(source, Source::Focused) && pid == own_pid;
        let cues = if redacted || own_window || pid != owner || !config.uses_nearby() {
            held.nearby.clear();
            Vec::new()
        } else {
            let before_empty = surrounding
                .as_ref()
                .is_none_or(|text| text.before.trim().is_empty());
            let key = (field_id, title.clone());
            held.nearby.fresh(&key, before_empty).unwrap_or_else(|| {
                held.nearby
                    .store(key, nearby::read(automation, &element, root))
            })
        };
        let trailing_edge = surrounding
            .as_ref()
            .filter(|text| {
                text.after.is_empty() && app.as_deref().is_some_and(reports_caret_at_line_start)
            })
            .and_then(|text| text.before.rsplit(['\r', '\n']).next())
            .filter(|line| !line.trim().is_empty())
            .map(is_rtl);
        let caret_area = caret_rect(&caret, bounds.as_ref(), foreground, trailing_edge, redacted);
        let dpi = monitor_dpi(caret_area.as_ref(), root);
        let key = StyleKey {
            field_id,
            dpi,
            text: surrounding
                .as_ref()
                .map(|text| (text.before.clone(), text.after.clone())),
        };
        let style = held.style(key, requested, || font(&caret, bounds.as_ref(), dpi));
        let element_rect = element.CurrentBoundingRectangle().ok().map(rect_of);
        let shape = held.shape(field_id, || {
            shape::of(automation, &element, &caret, root, element_rect)
        });
        let mut snapshot = FieldSnapshot::from_parts(
            config,
            FieldParts {
                field_id,
                app,
                window_title: title,
                surrounding,
                has_selection: has_selection(&element),
                is_password,
                composing: !redacted && composing(&element),
                private_window,
                language: input_language(root),
                placement: place(caret_area, element_rect, &work_areas()),
                style,
                after_color: ahead,
                nearby: cues,
            },
        );
        snapshot.bounds = shape::text_box(element_rect, shape.inset);
        snapshot.tab_moves_on = shape.tab_moves_on;
        Ok(Some(snapshot))
    }
}
