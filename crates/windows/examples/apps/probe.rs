use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use pith_core::{
    Action, Config, FieldSnapshot, MemoryKind, Note, Placement, Primer, Recalled, Rect, SkipReason,
    build, check,
};
use pith_windows::{Faults, Reader};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationTextPattern, IUIAutomationValuePattern,
    UIA_IsReadOnlyAttributeId, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_A, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_LEFT, VK_RIGHT, VK_TAB, VK_V, VK_Z,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SW_MAXIMIZE, SW_RESTORE, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, ShowWindow,
};

use crate::clipboard::{clipboard_text, set_clipboard_text};
use crate::common::{overlay_visible, overlay_window, screenshot, tail, window_rect};
use crate::input::{POLL, chord, focus_field, press, type_text, visible_titles, wait_for_window};
use crate::launch::{Target, launch, marker};
use crate::report::{Case, Field, Row, Variant};

const TYPED: &str = "Hi Sarah, thanks for sending the revised contract. I reviewed the payment terms and they look good to";
const FIELD_READY_WAIT: Duration = Duration::from_secs(20);
const TEXT_READ_WAIT: Duration = Duration::from_secs(10);
const SHOW_WAIT: Duration = Duration::from_secs(45);
const READ_WAIT: Duration = Duration::from_secs(5);
const SHOW_SETTLE: Duration = Duration::from_millis(1000);
const ACCEPT_SETTLE: Duration = Duration::from_millis(3000);
const QUIET_WAIT: Duration = Duration::from_secs(10);
const CONTINUED: &str = " Let me know if that works for";
const MIDLINE_AFTER: &str = " by Friday if anything changes";
const MIDLINE_TYPED: &str = "me. Please let me ";
const MIDLINE_QUIET: Duration = Duration::from_secs(3);
const TAIL_CHARS: usize = 40;
const SAVED_SENTENCE: &str = "revised contract";
const LOST_READS: u32 = 20;
const AFTER_LOST: &str = " you, and please tell me when the printed copies are ready to";
const SLOW_READ: Duration = Duration::from_millis(400);
const PASTED: &str = " The garden shed needs a new roof before the rain starts in autumn. ";
const PASTED_SENTENCE: &str = "garden shed";
const AFTER_PASTE: &str = "Thanks again for your patience with all of this. ";
const CLIPBOARD_SENTINEL: &str = "text the harness left on the clipboard";
const SAME_SIZE_PX: f32 = 1.0;
const FOLLOW_SETTLE: Duration = Duration::from_millis(1500);
const FOLLOW_SHIFT_PX: i32 = 120;
const FOLLOW_SLACK_PX: i32 = 12;
const FOLLOW_WITHIN: Duration = Duration::from_millis(1500);
const FOLLOW_SAMPLE: Duration = Duration::from_millis(10);
const BOX_EDGE_SLACK_PX: i32 = 4;
const NARROW_AT_MOST_PX: i32 = 700;

pub struct Rig {
    pub config: Config,
    pub actions: Receiver<Action>,
    pub probe: Reader,
    pub probed: Receiver<(Option<FieldSnapshot>, Option<u64>)>,
    pub probe_id: u64,
    pub faults: Faults,
}

impl Rig {
    fn read(&mut self) -> Option<FieldSnapshot> {
        self.probe_id += 1;
        self.probe.request(self.probe_id);
        let deadline = Instant::now() + READ_WAIT;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match self.probed.recv_timeout(remaining) {
                Ok((snapshot, served)) if served == Some(self.probe_id) => return snapshot,
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }

    fn read_until(
        &mut self,
        wait: Duration,
        accept: impl Fn(&FieldSnapshot) -> bool,
    ) -> Option<FieldSnapshot> {
        let started = Instant::now();
        let mut last = None;
        while started.elapsed() < wait {
            last = self.read();
            if last.as_ref().is_some_and(&accept) {
                break;
            }
            std::thread::sleep(POLL);
        }
        last
    }

    pub fn drain(&self) {
        while self.actions.try_recv().is_ok() {}
    }

    fn settle(&self, quiet: Duration) -> Vec<Action> {
        let mut seen = Vec::new();
        while let Ok(action) = self.actions.recv_timeout(quiet) {
            seen.push(action);
        }
        seen
    }

    fn watch(&self, window: Duration) -> Vec<Action> {
        let deadline = Instant::now() + window;
        let mut seen = Vec::new();
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match self.actions.recv_timeout(remaining) {
                Ok(action) => seen.push(action),
                Err(_) => break,
            }
        }
        seen
    }

    pub fn until_show(&self) -> (Vec<Action>, Option<Duration>) {
        self.until_show_within(SHOW_WAIT)
    }

    pub fn until_show_within(&self, wait: Duration) -> (Vec<Action>, Option<Duration>) {
        let started = Instant::now();
        let mut seen = Vec::new();
        while let Some(remaining) = wait.checked_sub(started.elapsed()) {
            match self.actions.recv_timeout(remaining) {
                Ok(action) => {
                    let shows = shown(&action).is_some();
                    seen.push(action);
                    if shows {
                        return (seen, Some(started.elapsed()));
                    }
                }
                Err(_) => break,
            }
        }
        (seen, None)
    }

    pub fn until_insert(&self, wait: Duration) -> Option<String> {
        let deadline = Instant::now() + wait;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match self.actions.recv_timeout(remaining) {
                Ok(Action::Insert(text)) => return Some(text),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        None
    }

    fn wait_show(&self) -> (Vec<Action>, Option<(Duration, String, Placement)>) {
        let (seen, latency) = self.until_show();
        let shown =
            latest_show(&seen).and_then(|(text, placement)| Some((latency?, text, placement)));
        (seen, shown)
    }
}

fn shown(action: &Action) -> Option<(String, Placement)> {
    match action {
        Action::Show {
            cuts, placement, ..
        } => Some((cuts.first().cloned().unwrap_or_default(), *placement)),
        _ => None,
    }
}

fn latest_show(seen: &[Action]) -> Option<(String, Placement)> {
    seen.iter().rev().find_map(shown)
}

fn inserted(seen: &[Action]) -> String {
    seen.iter()
        .filter_map(|action| match action {
            Action::Insert(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn remembered(seen: &[Action]) -> Vec<Note> {
    seen.iter()
        .filter_map(|action| match action {
            Action::Remember(notes) => Some(notes.iter().cloned()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn focused_bounds() -> Option<RECT> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let automation =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .ok()?;
        automation
            .GetFocusedElement()
            .and_then(|element| element.CurrentBoundingRectangle())
            .ok()
    }
}

fn empty_facts() -> String {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(automation) =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
        else {
            return "uia unavailable".to_string();
        };
        let Ok(element) = automation.GetFocusedElement() else {
            return "no focused element".to_string();
        };
        let name = element.CurrentName().map(|v| v.display().to_string()).ok();
        let help = element
            .CurrentHelpText()
            .map(|v| v.display().to_string())
            .ok();
        let value = element
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|pattern| pattern.CurrentValue())
            .map(|v| v.display().to_string())
            .ok();
        let document = element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .and_then(|pattern| pattern.DocumentRange());
        let text = document
            .as_ref()
            .ok()
            .and_then(|range| range.GetText(-1).ok())
            .map(|v| v.display().to_string());
        let read_only = document
            .as_ref()
            .ok()
            .and_then(|range| range.GetAttributeValue(UIA_IsReadOnlyAttributeId).ok())
            .and_then(|v| bool::try_from(&v).ok());
        format!(
            "name {name:?} help {help:?} value {value:?} document {text:?} read-only {read_only:?}"
        )
    }
}

fn rect_cell(kind: &str, rect: Rect, window: RECT) -> String {
    let inside = rect.x >= window.left
        && rect.y >= window.top
        && rect.x <= window.right
        && rect.y <= window.bottom;
    let place = if inside { "" } else { ", outside the window" };
    format!(
        "{kind} {},{} {}x{}{place}",
        rect.x, rect.y, rect.width, rect.height
    )
}

fn caret_cell(placement: Option<Placement>, window: RECT) -> String {
    match placement {
        Some(Placement::Inline(rect)) => rect_cell("inline", rect, window),
        Some(Placement::Anchored(rect)) => rect_cell("pill", rect, window),
        Some(Placement::BelowCaret(rect)) => rect_cell("below caret", rect, window),
        None => "none".to_string(),
    }
}

fn whole_screen() -> RECT {
    unsafe {
        RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        }
    }
}

fn focused_element() -> String {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(automation) =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
        else {
            return "uia unavailable".to_string();
        };
        match automation.GetFocusedElement() {
            Err(error) => format!("no focused element: {error}"),
            Ok(element) => {
                let class = element
                    .CurrentClassName()
                    .map(|name| name.display().to_string())
                    .unwrap_or_default();
                let control = element.CurrentControlType().map(|kind| kind.0).unwrap_or(0);
                let text = element.GetCurrentPattern(UIA_TextPatternId).is_ok();
                let name = element
                    .CurrentName()
                    .map(|name| tail(&name.display().to_string(), TAIL_CHARS))
                    .unwrap_or_default();
                let rect = element.CurrentBoundingRectangle().ok();
                let parent = automation
                    .ControlViewWalker()
                    .and_then(|walker| walker.GetParentElement(&element))
                    .and_then(|parent| parent.CurrentControlType())
                    .map(|kind| kind.0);
                format!(
                    "focused `{class}` named `{name}` control {control} text pattern {text} rect {rect:?} parent {parent:?}"
                )
            }
        }
    }
}

fn reads_cell(snapshot: Option<&FieldSnapshot>) -> Result<(), String> {
    match snapshot {
        None => Err("the reader returned nothing".to_string()),
        Some(snapshot) if snapshot.before.trim_end().ends_with(TYPED) => Ok(()),
        Some(snapshot) if snapshot.before.is_empty() => Err("text is empty".to_string()),
        Some(snapshot) => Err(format!("got `{}`", tail(&snapshot.before, TAIL_CHARS))),
    }
}

fn nearby_cell(rig: &mut Rig) -> String {
    let mut timed = |nearby_context: bool| {
        rig.probe.set_config(&Config {
            nearby_context,
            ..rig.config.clone()
        });
        let started = Instant::now();
        let snapshot = rig.read();
        (snapshot, started.elapsed())
    };
    let (_, plain) = timed(false);
    let (snapshot, walked) = timed(true);
    let cues = snapshot.map_or(0, |snapshot| snapshot.nearby.len());
    format!(
        "{cues} cues, {} ms",
        walked.saturating_sub(plain).as_millis()
    )
}

fn field_ready(rig: &mut Rig, hwnd: HWND, out: &Path, shot: &str, row: &mut Row) -> bool {
    focus_field(hwnd);
    if rig.read_until(FIELD_READY_WAIT, |_| true).is_some() {
        return true;
    }
    row.reads = "no".to_string();
    row.fail(format!(
        "no readable field after {} s: {}, {}",
        FIELD_READY_WAIT.as_secs(),
        focused_element(),
        visible_titles()
    ));
    screenshot(whole_screen(), &out.join(format!("{shot}-unreadable.png")));
    false
}

fn ghost_left() -> Option<i32> {
    overlay_window()
        .filter(|_| overlay_visible())
        .map(|ghost| window_rect(ghost).left)
}

fn narrow_cell(rig: &mut Rig, row: &mut Row) {
    let overlay = overlay_window()
        .filter(|_| overlay_visible())
        .map(window_rect);
    let editor = focused_bounds();
    let bounds = rig.read().and_then(|snapshot| snapshot.bounds);
    let (Some(overlay), Some(editor), Some(bounds)) = (overlay, editor, bounds) else {
        row.fail(format!(
            "narrow box: overlay {overlay:?}, editor {editor:?}, bounds {bounds:?}"
        ));
        return;
    };
    let width = editor.right - editor.left;
    let inside = overlay.left >= editor.left - BOX_EDGE_SLACK_PX
        && overlay.right <= editor.right + BOX_EDGE_SLACK_PX;
    let told = bounds.x >= editor.left - BOX_EDGE_SLACK_PX
        && bounds.x + bounds.width <= editor.right + BOX_EDGE_SLACK_PX;
    row.follow = format!(
        "{}; box {}..{} ({width} px), ghost {}..{}, read bounds {}..{}",
        row.follow,
        editor.left,
        editor.right,
        overlay.left,
        overlay.right,
        bounds.x,
        bounds.x + bounds.width
    );
    if width > NARROW_AT_MOST_PX {
        row.fail(format!(
            "narrow box: the box is {width} px wide, not narrow"
        ));
    }
    if !inside {
        row.fail("narrow box: the ghost reaches outside the text box");
    }
    if !told {
        row.fail("narrow box: the field bounds Pith read reach outside the text box");
    }
}

fn move_window(hwnd: HWND, left: i32, top: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            left,
            top,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

fn follow_cell(row: &mut Row, hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_RESTORE);
    }
    std::thread::sleep(FOLLOW_SETTLE);
    let Some(start) = ghost_left() else {
        row.follow = "not tried, the ghost was gone after the window was restored".to_string();
        unsafe {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
        return;
    };
    let rect = window_rect(hwnd);
    move_window(hwnd, rect.left + FOLLOW_SHIFT_PX, rect.top);
    let moved = Instant::now();
    let followed = loop {
        if ghost_left()
            .is_some_and(|left| (left - start - FOLLOW_SHIFT_PX).abs() <= FOLLOW_SLACK_PX)
        {
            break Some(moved.elapsed());
        }
        if moved.elapsed() > FOLLOW_WITHIN {
            break None;
        }
        std::thread::sleep(FOLLOW_SAMPLE);
    };
    match followed {
        Some(took) => row.follow = format!("yes, after {} ms", took.as_millis()),
        None => {
            row.follow = format!(
                "no, ghost at {:?} after {} ms, expected {}",
                ghost_left(),
                FOLLOW_WITHIN.as_millis(),
                start + FOLLOW_SHIFT_PX
            );
            row.fail("the ghost did not follow the moved window");
        }
    }
    move_window(hwnd, rect.left, rect.top);
    unsafe {
        let _ = ShowWindow(hwnd, SW_MAXIMIZE);
    }
    std::thread::sleep(FOLLOW_SETTLE);
}

fn exact_cell(snapshot: Option<&FieldSnapshot>, config: &Config) -> Result<(), String> {
    let snapshot = snapshot.ok_or_else(|| "the reader returned nothing".to_string())?;
    let request = build(snapshot, config, &Primer::default(), &Recalled::default());
    let sent = format!("{}{}", request.prompt, request.forced_prefix);
    if snapshot.before.ends_with(TYPED) && snapshot.after.text().is_empty() && sent.ends_with(TYPED)
    {
        Ok(())
    } else {
        Err(format!(
            "before ends `{:?}` after `{:?}` prompt ends `{:?}`",
            tail(&snapshot.before, TAIL_CHARS),
            tail(snapshot.after.text(), TAIL_CHARS),
            tail(&sent, TAIL_CHARS)
        ))
    }
}

fn type_typed(rig: &mut Rig, row: &mut Row, window: RECT, field: Field) -> Option<FieldSnapshot> {
    type_text(TYPED);
    let typed = rig.read_until(TEXT_READ_WAIT, |snapshot| {
        snapshot.before.trim_end().ends_with(TYPED)
    });
    let verdict = match field {
        Field::Quill => reads_cell(typed.as_ref()).and(exact_cell(typed.as_ref(), &rig.config)),
        _ => reads_cell(typed.as_ref()),
    };
    match verdict {
        Ok(()) => row.reads = "yes".to_string(),
        Err(reason) => {
            row.reads = format!("no, {reason}");
            row.fail(format!("reads: {reason}"));
        }
    }
    row.caret = caret_cell(typed.as_ref().and_then(|s| s.placement), window);
    typed
}

fn before_of(typed: Option<&FieldSnapshot>) -> String {
    typed.map(|s| s.before.clone()).unwrap_or_default()
}

fn empty_box(rig: &mut Rig, row: &mut Row) -> Option<FieldSnapshot> {
    let Some(empty) = rig.read_until(TEXT_READ_WAIT, |snapshot| snapshot.before.is_empty()) else {
        row.empty = "no, the empty box was not read".to_string();
        row.fail("empty box: not read");
        return None;
    };
    let editor = focused_bounds();
    let at_caret = match (empty.placement, editor) {
        (Some(Placement::Inline(caret)), Some(editor)) => {
            let (x, y) = (caret.x, caret.y + caret.height / 2);
            (editor.left..=editor.right).contains(&x) && (editor.top..=editor.bottom).contains(&y)
        }
        _ => false,
    };
    row.empty = format!(
        "{}; before {:?} {} font {:?} {:?} editor {:?}",
        empty_facts(),
        tail(&empty.before, TAIL_CHARS),
        caret_cell(empty.placement, editor.unwrap_or_default()),
        empty.style.family,
        empty.style.px,
        editor.map(|e| (e.left, e.top, e.right, e.bottom)),
    );
    if !at_caret {
        row.fail("empty box: the caret is not inline inside the editor");
    }
    Some(empty)
}

fn same_size_as_typed(row: &mut Row, empty: &FieldSnapshot, typed: Option<&FieldSnapshot>) {
    let typed_px = typed.and_then(|snapshot| snapshot.style.px);
    let same = match (empty.style.px, typed_px) {
        (Some(a), Some(b)) => (a - b).abs() <= SAME_SIZE_PX,
        _ => false,
    };
    row.empty = format!("{}, typed font {typed_px:?}", row.empty);
    if !same {
        row.fail(format!(
            "empty box: font size {:?} px is not the typed text's {typed_px:?} px",
            empty.style.px
        ));
    }
}

fn saved_cell(row: &mut Row, saved: &[Note]) {
    let wrote: Vec<&str> = saved
        .iter()
        .filter(|note| note.kind == MemoryKind::Wrote)
        .map(|note| note.text.as_str())
        .collect();
    if wrote.iter().any(|text| text.contains(SAVED_SENTENCE)) {
        row.memory = format!("yes, wrote {wrote:?}");
    } else {
        row.memory = format!(
            "no, wrote {wrote:?}, {} other notes",
            saved.len() - wrote.len()
        );
        row.fail("the typed sentence was not saved to Memory");
    }
}

fn undo_cell(rig: &mut Rig, row: &mut Row, before: &str) {
    rig.drain();
    chord(VK_CONTROL, VK_Z);
    let undone = rig.read_until(TEXT_READ_WAIT, |snapshot| {
        snapshot.before.len() <= before.len()
    });
    match undone {
        Some(snapshot) if snapshot.before == before => {
            row.undo = "yes, one Ctrl+Z restores the text".to_string();
        }
        other => {
            let got = other.map(|snapshot| tail(&snapshot.before, TAIL_CHARS));
            row.undo = format!("no, expected `{}` got {got:?}", tail(before, TAIL_CHARS));
            row.fail("one Ctrl+Z did not restore the text before the accept");
        }
    }
}

fn tab_goes_to_page(rig: &mut Rig, before: &str, row: &mut Row) -> Vec<Action> {
    rig.drain();
    press(VK_TAB);
    let after_tab = rig.settle(ACCEPT_SETTLE);
    let took = rig.read_until(TEXT_READ_WAIT, |snapshot| {
        snapshot.before.len() > before.len()
    });
    if !inserted(&after_tab).is_empty() {
        row.accept = "no, Pith inserted on Tab".to_string();
        row.fail("Pith took Tab from the other tool");
    } else if took.is_none() {
        row.accept = "no, the page did not take Tab".to_string();
        row.fail("Tab did not reach the page");
    } else {
        row.accept = "yes, the page took Tab and Pith inserted nothing".to_string();
    }
    after_tab
}

fn exercise_other_tool(
    rig: &mut Rig,
    hwnd: HWND,
    out: &Path,
    shot: &str,
    row: &mut Row,
    variant: Variant,
    field: Field,
) {
    let window = window_rect(hwnd);
    if !field_ready(rig, hwnd, out, shot, row) {
        return;
    }
    rig.drain();
    let before = before_of(type_typed(rig, row, window, field).as_ref());
    let focus_then = focused_element();
    let seen = rig.watch(QUIET_WAIT);
    let visible = overlay_visible();
    screenshot(whole_screen(), &out.join(format!("{shot}.png")));
    let showed = latest_show(&seen);
    let armed = seen.contains(&Action::ArmKeys);
    if showed.is_none() && !visible && !armed {
        let rule = if variant == Variant::GhostText {
            " (read as another tool's grey text after the cursor)"
        } else {
            ""
        };
        row.ghost = format!(
            "quiet for {} s{rule}, overlay not visible, Tab not armed",
            QUIET_WAIT.as_secs()
        );
    } else {
        let text = showed.map(|(text, _)| tail(&text, TAIL_CHARS));
        row.ghost = format!("no, Pith showed {text:?}, overlay visible {visible}, armed {armed}");
        row.fail("Pith suggested while another tool's grey text was showing");
    }
    let mut until_escape = Vec::new();
    if variant == Variant::GhostMark {
        until_escape = tab_goes_to_page(rig, &before, row);
    }
    until_escape.extend(rig.actions.try_iter());
    let armed = until_escape.contains(&Action::ArmKeys);
    let focus_at_escape = focused_element();
    press(VK_ESCAPE);
    rig.drain();
    type_text(CONTINUED);
    let (_, back) = rig.until_show();
    match back {
        Some(latency) => {
            row.ghost = format!("{}, back after {} ms", row.ghost, latency.as_millis())
        }
        None => {
            let last = rig.read();
            screenshot(whole_screen(), &out.join(format!("{shot}-back.png")));
            row.fail(format!(
                "no suggestion {} s after the other tool was gone: {} (was {focus_then}, at Esc {focus_at_escape}, Pith armed its keys since Tab {armed}), {}",
                SHOW_WAIT.as_secs(),
                focused_element(),
                last.map_or("nothing read".to_string(), |snapshot| describe(
                    &snapshot,
                    &rig.config
                ))
            ));
        }
    }
}

fn describe(snapshot: &FieldSnapshot, config: &Config) -> String {
    format!(
        "before `{}` after `{}` verdict {:?}",
        tail(&snapshot.before, TAIL_CHARS),
        tail(snapshot.after.text(), TAIL_CHARS),
        check(snapshot, config)
    )
}

fn exercise_single_line(rig: &mut Rig, hwnd: HWND, out: &Path, shot: &str, row: &mut Row) {
    let window = window_rect(hwnd);
    if !field_ready(rig, hwnd, out, shot, row) {
        return;
    }
    rig.drain();
    type_typed(rig, row, window, Field::Input);
    let (_, shown) = rig.wait_show();
    if shown.is_none() {
        row.ghost = format!("no, nothing in {} s", SHOW_WAIT.as_secs());
        row.fail("no ghost suggestion in the single-line field");
        return;
    }
    row.ghost = "yes".to_string();
    rig.settle(SHOW_SETTLE);
    if !overlay_visible() {
        row.fail("single-line field: overlay not visible before Tab");
    }
    let hint = rig.read().is_some_and(|snapshot| snapshot.tab_moves_on);
    if !hint {
        row.fail("single-line field: Pith did not read that Tab moves on here");
    }
    let focus_then = focused_element();
    rig.drain();
    press(VK_TAB);
    let after_tab = rig.settle(ACCEPT_SETTLE);
    let moved = focused_element() != focus_then;
    if !inserted(&after_tab).is_empty() || !moved {
        row.accept = format!(
            "no, Tab inserted {:?} and focus moved {moved}",
            inserted(&after_tab)
        );
        row.fail("Tab did not move focus in a single-line field");
    } else {
        row.accept = "Tab moved focus".to_string();
    }
    focus_field(hwnd);
    chord(VK_CONTROL, VK_A);
    press(VK_BACK);
    if empty_box(rig, row).is_none() {
        return;
    }
    rig.drain();
    type_typed(rig, row, window, Field::Input);
    let (_, back) = rig.until_show();
    if back.is_none() {
        row.fail("no suggestion after returning to the single-line field");
        return;
    }
    rig.settle(SHOW_SETTLE);
    let visible = overlay_visible();
    chord(VK_CONTROL, VK_RIGHT);
    let after_key = rig.settle(ACCEPT_SETTLE);
    if inserted(&after_key).is_empty() {
        let read = rig
            .read()
            .map(|snapshot| tail(&snapshot.before, TAIL_CHARS));
        row.fail(format!(
            "Ctrl+Right did not accept in a single-line field: overlay visible {visible}, text now {read:?}"
        ));
    } else {
        row.accept = format!("{}, Ctrl+Right accepted", row.accept);
    }
}

fn exercise_midline(
    rig: &mut Rig,
    hwnd: HWND,
    out: &Path,
    shot: &str,
    row: &mut Row,
    field: Field,
) {
    let window = window_rect(hwnd);
    if !field_ready(rig, hwnd, out, shot, row) {
        return;
    }
    rig.drain();
    type_typed(rig, row, window, field);
    type_text(MIDLINE_AFTER);
    for _ in MIDLINE_AFTER.split_whitespace() {
        chord(VK_CONTROL, VK_LEFT);
    }
    let wanted_after = MIDLINE_AFTER.trim_start();
    let placed = rig.read_until(TEXT_READ_WAIT, |snapshot| {
        snapshot.after.text() == wanted_after
    });
    let verdict = placed.as_ref().map(|snapshot| check(snapshot, &rig.config));
    if verdict != Some(Err(SkipReason::TextAfterCaret)) {
        let got = placed.map(|snapshot| describe(&snapshot, &rig.config));
        row.fail(format!(
            "the caret was not read in front of the text: {got:?}"
        ));
        return;
    }
    rig.settle(SHOW_SETTLE);
    let seen = rig.watch(MIDLINE_QUIET);
    if latest_show(&seen).is_some() || overlay_visible() {
        row.fail("Pith suggested after the caret was moved into the text without typing");
    }
    rig.drain();
    type_text(MIDLINE_TYPED);
    let (mut seen, shown) = rig.wait_show();
    seen.extend(rig.settle(SHOW_SETTLE));
    let Some((latency, first, first_placement)) = shown else {
        row.ghost = format!("no, nothing in {} s", SHOW_WAIT.as_secs());
        row.fail("no suggestion while typing in front of text");
        return;
    };
    let visible = overlay_visible();
    screenshot(whole_screen(), &out.join(format!("{shot}.png")));
    let (text, placement) = latest_show(&seen).unwrap_or((first, first_placement));
    let pill = matches!(placement, Placement::Anchored(_) | Placement::BelowCaret(_));
    row.ghost = format!(
        "yes `{}`, {} ms, overlay {}{}",
        tail(&text, TAIL_CHARS),
        latency.as_millis(),
        if visible { "visible" } else { "not visible" },
        if pill { ", drawn as a pill" } else { "" }
    );
    if !visible {
        row.fail("overlay not visible");
    }
    if !pill {
        row.fail("a suggestion in front of text was drawn inline over that text");
    }
    let typed = rig.read_until(TEXT_READ_WAIT, |snapshot| {
        snapshot.before.ends_with(MIDLINE_TYPED)
    });
    let before = before_of(typed.as_ref());
    rig.drain();
    press(VK_TAB);
    let after_accept = rig.settle(ACCEPT_SETTLE);
    let insert = inserted(&after_accept);
    let landed = rig.read_until(TEXT_READ_WAIT, |snapshot| {
        snapshot.before.len() > before.len()
    });
    let expected = format!("{before}{insert}");
    let kept = landed.as_ref().is_some_and(|snapshot| {
        snapshot.before == expected
            && snapshot.after.text() == wanted_after
            && !format!("{}{}", snapshot.before, snapshot.after.text()).contains("  ")
    });
    if insert.is_empty() {
        row.accept = "no, Pith did not insert".to_string();
        row.fail("accept inserted nothing");
    } else if kept {
        row.accept = "yes, the text after the caret is kept".to_string();
        undo_cell(rig, row, &before);
    } else {
        let got = landed.map(|snapshot| {
            format!(
                "{} | {}",
                tail(&snapshot.before, TAIL_CHARS),
                tail(snapshot.after.text(), TAIL_CHARS)
            )
        });
        row.accept = format!(
            "no, expected `{}` then `{wanted_after}`, got {got:?}",
            tail(&expected, TAIL_CHARS)
        );
        row.fail("the accepted text did not land in front of the text after the caret");
    }
}

fn exercise(
    rig: &mut Rig,
    hwnd: HWND,
    out: &Path,
    shot: &str,
    row: &mut Row,
    field: Field,
    variant: Variant,
) {
    let window = window_rect(hwnd);
    if !field_ready(rig, hwnd, out, shot, row) {
        return;
    }
    row.nearby = nearby_cell(rig);
    let empty = matches!(field, Field::Quill)
        .then(|| empty_box(rig, row))
        .flatten();
    rig.drain();
    let typed = type_typed(rig, row, window, field);
    if let Some(empty) = &empty {
        same_size_as_typed(row, empty, typed.as_ref());
    }
    let before = before_of(typed.as_ref());
    let (mut seen, shown) = rig.wait_show();
    seen.extend(rig.settle(SHOW_SETTLE));
    saved_cell(row, &remembered(&seen));
    let Some((latency, first, first_placement)) = shown else {
        row.ghost = format!("no, nothing in {} s", SHOW_WAIT.as_secs());
        row.fail("no ghost suggestion");
        return;
    };
    let visible = overlay_visible();
    screenshot(whole_screen(), &out.join(format!("{shot}.png")));
    let (text, placement) = latest_show(&seen).unwrap_or((first, first_placement));
    row.ghost = format!(
        "yes `{}`, {} ms, overlay {}{}",
        tail(&text, TAIL_CHARS),
        latency.as_millis(),
        if visible { "visible" } else { "not visible" },
        if matches!(placement, Placement::Anchored(_) | Placement::BelowCaret(_)) {
            ", drawn as a pill"
        } else {
            ""
        }
    );
    if !visible {
        row.fail("overlay not visible");
    } else {
        if variant == Variant::Narrow {
            narrow_cell(rig, row);
        }
        follow_cell(row, hwnd);
    }
    rig.drain();
    let clipboard_set = set_clipboard_text(CLIPBOARD_SENTINEL);
    press(VK_TAB);
    let after_accept = rig.settle(ACCEPT_SETTLE);
    let insert = inserted(&after_accept);
    let after = rig.read_until(TEXT_READ_WAIT, |snapshot| {
        snapshot.before.len() > before.len()
    });
    let expected = format!("{before}{insert}");
    let landed = after
        .as_ref()
        .is_some_and(|snapshot| snapshot.before == expected);
    let clipboard = clipboard_text();
    if insert.is_empty() {
        row.accept = "no, Pith did not insert".to_string();
        row.fail("accept inserted nothing");
    } else if landed {
        row.accept = "yes".to_string();
        if !matches!(field, Field::Native) {
            undo_cell(rig, row, &before);
        }
    } else {
        let got = after.map(|snapshot| tail(&snapshot.before, TAIL_CHARS));
        row.accept = format!("no, expected `{}` got {got:?}", tail(&expected, TAIL_CHARS));
        row.fail("accepted text did not land");
    }
    if !clipboard_set {
        row.fail("the harness could not put text on the clipboard");
    } else if clipboard.as_deref() != Some(CLIPBOARD_SENTINEL) {
        row.fail(format!(
            "the clipboard was not put back after the accept: {:?}",
            clipboard.map(|text| tail(&text, TAIL_CHARS))
        ));
    }
}

fn exercise_slow_read(rig: &mut Rig, hwnd: HWND, out: &Path, shot: &str, row: &mut Row) {
    if !field_ready(rig, hwnd, out, shot, row) {
        return;
    }
    rig.drain();
    rig.faults.slow_reads(SLOW_READ);
    type_text(TYPED);
    let typed = rig.settle(ACCEPT_SETTLE);
    saved_cell(row, &remembered(&typed));
    if set_clipboard_text(PASTED) {
        type_text(". ");
        chord(VK_CONTROL, VK_V);
        type_text(AFTER_PASTE);
        let pasted = remembered(&rig.settle(ACCEPT_SETTLE));
        if pasted
            .iter()
            .any(|note| note.kind == MemoryKind::Wrote && note.text.contains(PASTED_SENTENCE))
        {
            row.fail("pasted text was saved to Memory as typed");
        }
        let landed = rig.read_until(TEXT_READ_WAIT, |snapshot| {
            snapshot.before.contains(PASTED_SENTENCE)
        });
        if landed.is_none() {
            row.fail("the paste did not land");
        }
    } else {
        row.fail("the harness could not put text on the clipboard");
    }
    rig.faults.slow_reads(Duration::ZERO);
}

fn exercise_lost_read(rig: &mut Rig, hwnd: HWND, out: &Path, shot: &str, row: &mut Row) {
    if !field_ready(rig, hwnd, out, shot, row) {
        return;
    }
    rig.drain();
    type_text(TYPED);
    if rig.wait_show().1.is_none() {
        row.fail("no suggestion before the failed reads");
        return;
    }
    rig.faults.lose_reads(LOST_READS);
    type_text(CONTINUED);
    rig.settle(SHOW_SETTLE);
    rig.drain();
    type_text(AFTER_LOST);
    match rig.until_show() {
        (_, Some(latency)) => row.ghost = format!("back after {} ms", latency.as_millis()),
        (_, None) => {
            row.ghost = format!("no, nothing in {} s", SHOW_WAIT.as_secs());
            row.fail("no suggestion after a few failed reads");
        }
    }
    rig.faults.lose_reads(0);
}

pub fn run_case(rig: &mut Rig, target: &Target, case: Case, out: &Path) -> Row {
    let mut row = Row::new(target.app, case);
    let launched = match launch(target, case) {
        Ok(launched) => launched,
        Err(error) => {
            row.fail(format!("launch: {error}"));
            return row;
        }
    };
    let title = marker(target.app, case);
    match wait_for_window(&title) {
        Some(hwnd) => {
            let shot = format!("{}-{}-{}", target.app, case.field, case.variant);
            if case.variant.ghost().is_some() {
                exercise_other_tool(rig, hwnd, out, &shot, &mut row, case.variant, case.field);
            } else if case.variant == Variant::LostRead {
                exercise_lost_read(rig, hwnd, out, &shot, &mut row);
            } else if case.variant == Variant::SlowRead {
                exercise_slow_read(rig, hwnd, out, &shot, &mut row);
            } else if case.variant == Variant::Midline {
                exercise_midline(rig, hwnd, out, &shot, &mut row, case.field);
            } else if matches!(case.field, Field::Input) {
                exercise_single_line(rig, hwnd, out, &shot, &mut row);
            } else {
                exercise(rig, hwnd, out, &shot, &mut row, case.field, case.variant);
            }
        }
        None => row.fail(format!("no window titled `{title}`: {}", visible_titles())),
    }
    launched.close(&title);
    row
}
