use std::time::{Duration, Instant};

use pith_core::{Action, AskReport, Chord, Glimpse, Setting};
use pith_windows::{Inbound, KeyAction};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::checks::input::post_session_change;
use crate::common::{announced_name, capture, wide, window_rect, window_title};
use crate::harness::clipboard::{clipboard_text, set_clipboard_text};
use crate::harness::rig::Rig;

const WAIT: Duration = Duration::from_secs(6);
const QUIET: Duration = Duration::from_millis(1200);
const PRESS_WAIT: Duration = Duration::from_secs(3);
const PRESS_ATTEMPTS: usize = 3;
const COPY_ID: i32 = 101;
const STATUS_ID: i32 = 102;
const OPEN_ID: i32 = 110;
const ROW_ID: i32 = 120;
const EXCLUDE_FROM_CAPTURE: u32 = 0x11;
const PAGE_TITLE: &str = "Pith e2e page";
const RECENT_QUESTION: &str = "kickoff call with initech finance";
const RECENT_TEXT: &str = "Vendor kickoff call with Initech finance is booked for Tuesday 9 April.";
const CHANGED_LINE: &str = "Zymurgy cellar inventory counted 4812 barrels on Monday morning.";
const CHANGED_QUESTION: &str = "zymurgy cellar inventory";
const LONG_LINE: &str = "Zymurgy cellar inventory notes: MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM MMMMMMMM";
const BANDS_SHOWN: usize = 5;
const FIELD_PAD: i32 = 12;
const MK_LBUTTON: usize = 1;
const CLICK_SPOT: isize = 0x000A_000A;
const INK_GAP: i32 = 60;
const SUGGESTED_KEY: &str = "Ctrl+Shift+F7";

fn panel() -> Option<HWND> {
    unsafe { FindWindowW(w!("PithAsk"), None) }
        .ok()
        .filter(|window| unsafe { IsWindowVisible(*window) }.as_bool())
}

fn panel_count() -> usize {
    let (mut count, mut after) = (0, None);
    while let Ok(found) = unsafe { FindWindowExW(None, after, w!("PithAsk"), None) } {
        count += 1;
        after = Some(found);
    }
    count
}

fn wait_until(limit: Duration, done: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    done()
}

fn edit_of(panel: HWND) -> Option<HWND> {
    let found = || unsafe { FindWindowExW(Some(panel), None, w!("RICHEDIT50W"), None) }.ok();
    wait_until(Duration::from_secs(3), || found().is_some());
    found()
}

fn stays_closed(limit: Duration) -> bool {
    !wait_until(limit, || panel_count() > 0)
}

fn stays_single(limit: Duration) -> bool {
    !wait_until(limit, || panel_count() != 1)
}

fn press_ask(rig: &Rig) -> Option<HWND> {
    rig.drain();
    let host = HWND(rig.page.host as _);
    for _ in 0..PRESS_ATTEMPTS {
        let focused = wait_until(Duration::from_secs(3), || unsafe {
            let _ = SetForegroundWindow(host);
            GetForegroundWindow() == host
        });
        if !focused {
            continue;
        }
        rig.key(KeyAction::Ask);
        if wait_until(PRESS_WAIT, || panel().is_some()) {
            return panel();
        }
    }
    None
}

fn submit(rig: &Rig, panel: HWND, question: &str) -> Option<AskReport> {
    let edit = edit_of(panel)?;
    let text = wide(question);
    unsafe {
        SendMessageW(
            edit,
            WM_LBUTTONDOWN,
            Some(WPARAM(MK_LBUTTON)),
            Some(LPARAM(CLICK_SPOT)),
        );
        SendMessageW(
            edit,
            WM_LBUTTONUP,
            Some(WPARAM(0)),
            Some(LPARAM(CLICK_SPOT)),
        );
        SendMessageW(
            edit,
            WM_SETTEXT,
            Some(WPARAM(0)),
            Some(LPARAM(text.as_ptr() as isize)),
        );
        PostMessageW(
            Some(edit),
            WM_KEYDOWN,
            WPARAM(usize::from(VK_RETURN.0)),
            LPARAM(0),
        )
        .ok()?;
    }
    let (action, _) = rig.wait_for(WAIT, |action| matches!(action, Action::Asked(_)))?;
    match action {
        Action::Asked(report) => Some(report),
        _ => None,
    }
}

fn escape(panel: HWND) -> bool {
    if let Some(edit) = edit_of(panel) {
        unsafe {
            let _ = PostMessageW(
                Some(edit),
                WM_KEYDOWN,
                WPARAM(usize::from(VK_ESCAPE.0)),
                LPARAM(0),
            );
        }
    }
    wait_until(WAIT, || panel_count() == 0)
}

fn affinity(window: HWND) -> u32 {
    let mut value = 0u32;
    unsafe {
        let _ = GetWindowDisplayAffinity(window, &mut value);
    }
    value
}

fn click(panel: HWND, id: i32) {
    if let Ok(button) = unsafe { GetDlgItem(Some(panel), id) } {
        unsafe {
            SendMessageW(button, BM_CLICK, None, None);
        }
    }
}

fn button_shown(panel: HWND, id: i32) -> bool {
    unsafe { GetDlgItem(Some(panel), id) }
        .map(|button| unsafe { IsWindowVisible(button) }.as_bool())
        .unwrap_or(false)
}

fn refused_with_nothing(report: &Option<AskReport>) -> bool {
    report
        .as_ref()
        .is_some_and(|report| report.refused && report.read_chars == 0 && report.hits.is_empty())
}

fn leave(rig: &Rig, panel: Option<HWND>) {
    if let Some(panel) = panel {
        escape(panel);
        wait_until(Duration::from_secs(2), || panel_count() == 0);
    }
    rig.drain();
}

pub(crate) fn ask_panel(rig: &mut Rig) {
    let page = rig.page;
    rig.use_field(page);
    let question = "when is the quarterly offsite planning dinner";
    rig.key(KeyAction::Ask);
    let closed = stays_closed(QUIET);
    rig.check(
        "ask: the key opens nothing while Ask is off",
        closed,
        format!("{} windows", panel_count()),
    );
    rig.apply(Setting::Ask(true));
    let opened = press_ask(rig);
    rig.check(
        "ask: the key opens the window",
        opened.is_some(),
        format!("{opened:?}"),
    );
    let Some(window) = opened else {
        return;
    };
    rig.check(
        "ask: the window is hidden from screen capture",
        affinity(window) == EXCLUDE_FROM_CAPTURE,
        format!("affinity {}", affinity(window)),
    );
    rig.apply(Setting::HideFromCapture(false));
    rig.check(
        "ask: the hide from screen sharing switch applies to the open window",
        wait_until(Duration::from_secs(3), || affinity(window) == 0),
        format!("affinity {}", affinity(window)),
    );
    rig.apply(Setting::HideFromCapture(true));
    rig.check(
        "ask: and turns the hiding back on",
        wait_until(Duration::from_secs(3), || {
            affinity(window) == EXCLUDE_FROM_CAPTURE
        }),
        format!("affinity {}", affinity(window)),
    );
    rig.key(KeyAction::Ask);
    std::thread::sleep(QUIET);
    let single = stays_single(QUIET);
    rig.check(
        "ask: a second press leaves one window",
        single,
        format!("{} windows", panel_count()),
    );
    let window = panel().unwrap_or(window);
    let report = submit(rig, window, question);
    rig.check(
        "ask: the answer comes from the page text with its source label",
        report.as_ref().is_some_and(|report| {
            !report.refused
                && report.read_chars > 0
                && report.hits.first().is_some_and(|hit| {
                    hit.excerpt.contains("3:30 pm")
                        && hit.label.contains(PAGE_TITLE)
                        && hit.label.starts_with("from ")
                })
        }),
        format!("{report:?}"),
    );
    rig.check(
        "ask: a row from a window that is still open gets an Open button",
        wait_until(Duration::from_secs(2), || button_shown(window, OPEN_ID)),
        String::new(),
    );
    click(window, COPY_ID);
    let copied = wait_until(Duration::from_secs(3), || {
        clipboard_text().is_some_and(|text| text.contains("3:30 pm"))
    });
    rig.check(
        "ask: Copy puts the sources on the clipboard",
        copied,
        format!("{:?}", clipboard_text().map(|text| text.len())),
    );
    enter_on_a_button(rig, window);
    names_are_spoken(rig, window);
    let none = submit(rig, window, "zebra quokka saxophone");
    rig.check(
        "ask: a question with no match shows no sources",
        none.as_ref().is_some_and(|report| report.hits.is_empty()),
        format!("{none:?}"),
    );
    for text in ["what is the weather", "budget"] {
        let report = submit(rig, window, text);
        rig.check(
            "ask: one everyday or short word does not pull in a random place",
            report.as_ref().is_some_and(|report| report.hits.is_empty()),
            format!("{text:?}: {report:?}"),
        );
    }
    let report = submit(rig, window, "finance");
    rig.check(
        "ask: one rare long word is enough",
        report.as_ref().is_some_and(|report| {
            report
                .hits
                .first()
                .is_some_and(|hit| hit.excerpt.contains("42,000"))
        }),
        format!("{report:?}"),
    );
    let hostile = [
        "__proto__".to_string(),
        "?!?! ... ,,,".to_string(),
        "offsite ".repeat(600),
    ];
    for text in &hostile {
        let report = submit(rig, window, text);
        rig.check(
            "ask: odd and very long questions are handled",
            report.is_some() && panel().is_some(),
            format!("{} chars", text.chars().count()),
        );
    }
    let window = second_press_reads_again(rig, window);
    let window = long_excerpts(rig, window);
    rig.check(
        "ask: Esc closes the window",
        escape(window),
        format!("{} windows", panel_count()),
    );
    refusals(rig);
    foreground_change(rig);
    key_is_suggested(rig);
    lock_closes_the_panel(rig);
    recent_work(rig);
    rig.apply(Setting::Ask(false));
    rig.key(KeyAction::Ask);
    let closed = stays_closed(QUIET);
    rig.check(
        "ask: turning Ask off stops the key",
        closed,
        format!("{} windows", panel_count()),
    );
    rig.use_field(rig.a);
}

const DISTRACTIONS: [(&str, &str); 4] = [
    (
        "Recipes - Google Chrome",
        "Slow roasted tomato soup needs basil, garlic and one hour in the oven.",
    ),
    (
        "Trains - Google Chrome",
        "The night train to Pune leaves platform four at ten past eleven.",
    ),
    (
        "Garden - Google Chrome",
        "Marigolds keep aphids away from the beans along the north fence.",
    ),
    (
        "Music - Google Chrome",
        "The tabla lesson moved to Saturday afternoon at the community hall.",
    ),
];

fn seed_recent(rig: &Rig) {
    let seen = |title: &str, text: &str| {
        rig.inbox.post(Inbound::Seen(Glimpse {
            app: "chrome.exe".to_string(),
            title: title.to_string(),
            text: text.to_string(),
            at: Instant::now(),
            window: 0,
        }));
    };
    seen("Calendar - Google Chrome", RECENT_TEXT);
    for (title, text) in DISTRACTIONS {
        seen(title, text);
    }
    rig.settle(Duration::from_millis(500));
}

fn finds_recent(report: &Option<AskReport>) -> bool {
    report.as_ref().is_some_and(|report| {
        report
            .hits
            .iter()
            .any(|hit| hit.excerpt.contains("Tuesday 9 April"))
    })
}

fn says_withheld(rig: &mut Rig, what: &str, window: Option<HWND>) {
    let status = window
        .map(|window| control_name(window, STATUS_ID))
        .unwrap_or_default();
    rig.check(
        &format!("ask: {what} says Pith does not read or search from it"),
        status.contains("does not read or search"),
        format!("{status:?}"),
    );
}

fn refusals(rig: &mut Rig) {
    let question = RECENT_QUESTION;
    rig.apply(Setting::RecentWork(true));
    seed_recent(rig);
    rig.use_field(rig.page);
    let window = press_ask(rig);
    let report = window.and_then(|window| submit(rig, window, question));
    rig.check(
        "ask: the seeded recent work is found from a normal window",
        finds_recent(&report),
        format!("{report:?}"),
    );
    leave(rig, window);
    rig.use_field(rig.form);
    let window = press_ask(rig);
    let report = window.and_then(|window| submit(rig, window, question));
    rig.check(
        "ask: a window with a password box is not read",
        refused_with_nothing(&report),
        format!("{report:?}"),
    );
    says_withheld(rig, "a window with a password box", window);
    leave(rig, window);
    rig.use_field(rig.page);
    let app = rig.read(rig.a).map(|snapshot| snapshot.app);
    rig.use_field(rig.page);
    if let Some(app) = app {
        rig.apply(Setting::Block(app.clone()));
        let window = press_ask(rig);
        let report = window.and_then(|window| submit(rig, window, question));
        rig.check(
            "ask: a blocked app is not read",
            refused_with_nothing(&report),
            format!("{report:?}"),
        );
        says_withheld(rig, "a blocked app", window);
        leave(rig, window);
        rig.apply(Setting::Unblock(app));
    }
    let host = HWND(rig.page.host as _);
    let private = wide(&format!("{PAGE_TITLE} - InPrivate"));
    let normal = wide(PAGE_TITLE);
    unsafe {
        let _ = SetWindowTextW(host, PCWSTR(private.as_ptr()));
    }
    let window = press_ask(rig);
    let report = window.and_then(|window| submit(rig, window, question));
    rig.check(
        "ask: a private window is not read",
        refused_with_nothing(&report),
        format!("{report:?}"),
    );
    says_withheld(rig, "a private window", window);
    leave(rig, window);
    unsafe {
        let _ = SetWindowTextW(host, PCWSTR(normal.as_ptr()));
    }
    rig.apply(Setting::RecentWork(false));
    rig.set_enabled(false);
    rig.key(KeyAction::Ask);
    let closed = stays_closed(QUIET);
    rig.check(
        "ask: nothing opens while Pith is paused",
        closed,
        format!("{} windows", panel_count()),
    );
    rig.set_enabled(true);
}

fn page_line(rig: &Rig) -> HWND {
    let host = HWND(rig.page.host as _);
    unsafe { FindWindowExW(Some(host), None, w!("STATIC"), None) }.unwrap_or_default()
}

fn second_press_reads_again(rig: &mut Rig, window: HWND) -> HWND {
    let line = page_line(rig);
    let original = window_title(line);
    let changed = wide(CHANGED_LINE);
    unsafe {
        let _ = SetWindowTextW(line, PCWSTR(changed.as_ptr()));
    }
    rig.key(KeyAction::Ask);
    let reopened = wait_until(Duration::from_secs(4), || {
        panel().is_some_and(|found| found != window)
    });
    let current = panel().unwrap_or(window);
    let report = submit(rig, current, CHANGED_QUESTION);
    rig.check(
        "ask: a second press closes the panel and reads the window again",
        reopened
            && report.as_ref().is_some_and(|report| {
                report
                    .hits
                    .iter()
                    .any(|hit| hit.excerpt.contains("4812 barrels"))
            }),
        format!("reopened {reopened}, {report:?}"),
    );
    let restored = wide(&original);
    unsafe {
        let _ = SetWindowTextW(line, PCWSTR(restored.as_ptr()));
    }
    current
}

fn enter_on_a_button(rig: &mut Rig, window: HWND) {
    let Ok(copy) = (unsafe { GetDlgItem(Some(window), COPY_ID) }) else {
        rig.check("ask: Enter on Copy setup", false, "no Copy button".into());
        return;
    };
    set_clipboard_text("untouched");
    rig.drain();
    unsafe {
        SendMessageW(
            window,
            WM_NEXTDLGCTL,
            Some(WPARAM(copy.0 as usize)),
            Some(LPARAM(1)),
        );
        let _ = PostMessageW(
            Some(copy),
            WM_KEYDOWN,
            WPARAM(usize::from(VK_RETURN.0)),
            LPARAM(0),
        );
    }
    let copied = wait_until(Duration::from_secs(3), || {
        clipboard_text().is_some_and(|text| text.contains("3:30 pm"))
    });
    let seen = rig.settle(Duration::from_millis(800));
    let searched = seen
        .iter()
        .filter(|action| matches!(action, Action::Asked(_)))
        .count();
    rig.check(
        "ask: Enter on the Copy button copies and does not search again",
        copied && searched == 0,
        format!("copied {copied}, searched {searched} times"),
    );
}

fn control_name(window: HWND, id: i32) -> String {
    unsafe { GetDlgItem(Some(window), id) }
        .ok()
        .and_then(announced_name)
        .unwrap_or_default()
}

fn names_are_spoken(rig: &mut Rig, window: HWND) {
    let edit = control_name(window, 100);
    let status = control_name(window, STATUS_ID);
    let row = control_name(window, ROW_ID);
    let open = control_name(window, OPEN_ID);
    let copy = control_name(window, COPY_ID);
    rig.check(
        "ask: the question box has an accessible name",
        edit.to_lowercase().contains("ask"),
        format!("{edit:?}"),
    );
    rig.check(
        "ask: the status line is a control with its text as the name",
        status.contains("Found"),
        format!("{status:?}"),
    );
    rig.check(
        "ask: a result row is a control named with its source and text",
        row.contains("3:30 pm") && row.contains(PAGE_TITLE),
        format!("{row:?}"),
    );
    rig.check(
        "ask: each Open button says which result it opens",
        open.starts_with("Open 1:") && open.contains(PAGE_TITLE),
        format!("{open:?}"),
    );
    rig.check(
        "ask: the Copy button has a name",
        copy.to_lowercase().contains("copy"),
        format!("{copy:?}"),
    );
}

fn ink_bands(pixels: &[u8], width: usize) -> usize {
    let background = [pixels[0], pixels[1], pixels[2]];
    let inked = |row: &[u8]| {
        row.as_chunks::<4>().0.iter().any(|pixel| {
            let spread: i32 = (0..3)
                .map(|channel| (i32::from(pixel[channel]) - i32::from(background[channel])).abs())
                .sum();
            spread > INK_GAP
        })
    };
    let mut bands = 0;
    let mut inside = false;
    for row in pixels.chunks_exact(width * 4) {
        let now = inked(row);
        if now && !inside {
            bands += 1;
        }
        inside = now;
    }
    bands
}

fn long_excerpts(rig: &mut Rig, window: HWND) -> HWND {
    let line = page_line(rig);
    let original = window_title(line);
    let long = wide(LONG_LINE);
    unsafe {
        let _ = SetWindowTextW(line, PCWSTR(long.as_ptr()));
    }
    rig.apply(Setting::HideFromCapture(false));
    leave(rig, Some(window));
    let Some(current) = press_ask(rig) else {
        rig.check("ask: long excerpt setup", false, "no panel".into());
        return window;
    };
    let report = submit(rig, current, CHANGED_QUESTION);
    wait_until(Duration::from_secs(3), || affinity(current) == 0);
    std::thread::sleep(Duration::from_millis(400));
    let (field, copy) = (
        edit_of(current).unwrap_or_default(),
        unsafe { GetDlgItem(Some(current), COPY_ID) }.unwrap_or_default(),
    );
    let (frame, typed, last) = (window_rect(current), window_rect(field), window_rect(copy));
    let pad = FIELD_PAD * unsafe { GetDpiForWindow(current) } as i32 / 96;
    let region = RECT {
        left: frame.left + pad,
        right: last.left - pad,
        top: typed.bottom + pad,
        bottom: last.top - 4,
    };
    let width = (region.right - region.left).max(1) as usize;
    let height = (region.bottom - region.top).max(1) as usize;
    let bands = if region.bottom > region.top && region.right > region.left {
        ink_bands(&capture(region), width)
    } else {
        0
    };
    rig.check(
        "ask: a long excerpt shows three lines under its label",
        report
            .as_ref()
            .is_some_and(|report| !report.hits.is_empty())
            && bands == BANDS_SHOWN,
        format!(
            "{bands} lines of ink in a {width}x{height} area, expected {BANDS_SHOWN}, {} hits",
            report.as_ref().map_or(0, |report| report.hits.len())
        ),
    );
    rig.apply(Setting::HideFromCapture(true));
    let restored = wide(&original);
    unsafe {
        let _ = SetWindowTextW(line, PCWSTR(restored.as_ptr()));
    }
    current
}

fn notices(rig: &Rig) -> usize {
    std::fs::read_to_string(rig.data_dir.join("pith.log"))
        .map(|log| log.matches(" notice: Ask did not open").count())
        .unwrap_or(0)
}

fn foreground_change(rig: &mut Rig) {
    rig.apply(Setting::Ask(true));
    rig.use_field(rig.page);
    let page = HWND(rig.page.host as _);
    let other = HWND(rig.b.host as _);
    let mut told = false;
    for delay in [0u64, 4, 10, 20, 40, 80] {
        let before = notices(rig);
        wait_until(Duration::from_secs(3), || unsafe {
            let _ = SetForegroundWindow(page);
            GetForegroundWindow() == page
        });
        std::thread::sleep(Duration::from_millis(300));
        rig.key(KeyAction::Ask);
        std::thread::sleep(Duration::from_millis(delay));
        unsafe {
            let _ = SetForegroundWindow(other);
        }
        told = wait_until(Duration::from_millis(2500), || notices(rig) > before);
        if let Some(stray) = panel() {
            escape(stray);
        }
        if told {
            break;
        }
    }
    rig.check(
        "ask: a key press that cannot open the panel says so",
        told,
        format!("{} notices in the log", notices(rig)),
    );
    rig.drain();
}

fn key_is_suggested(rig: &mut Rig) {
    rig.apply(Setting::Ask(false));
    rig.apply(Setting::Bind(KeyAction::Ask, 0, None));
    rig.apply(Setting::Ask(true));
    let opened = press_ask(rig);
    rig.check(
        "ask: turning Ask on gives it a suggested key",
        opened.is_some(),
        format!("{} windows", panel_count()),
    );
    leave(rig, opened);
    rig.apply(Setting::Bind(
        KeyAction::Ask,
        0,
        Chord::parse(SUGGESTED_KEY).ok(),
    ));
}

fn lock_closes_the_panel(rig: &mut Rig) {
    let opened = press_ask(rig);
    if opened.is_none() {
        rig.check("ask: lock setup", false, "no panel".into());
        return;
    }
    post_session_change(WTS_SESSION_LOCK);
    let closed = wait_until(Duration::from_secs(3), || panel_count() == 0);
    rig.check(
        "ask: locking the session closes the panel",
        closed,
        format!("{} windows", panel_count()),
    );
    rig.drain();
}

fn recent_work(rig: &mut Rig) {
    rig.apply(Setting::RecentWork(true));
    same_window_twice(rig);
    rig.inbox.post(Inbound::Seen(Glimpse {
        app: "chrome.exe".to_string(),
        title: "Calendar - Google Chrome".to_string(),
        text: "Vendor kickoff call with Initech finance is booked for Tuesday 9 April.".to_string(),
        at: Instant::now(),
        window: 0,
    }));
    rig.settle(Duration::from_millis(500));
    let window = press_ask(rig);
    let report = window.and_then(|window| submit(rig, window, "kickoff call with initech finance"));
    let report = if report.is_none() {
        rig.check(
            "ask: the panel opened for the recent work question",
            window.is_some(),
            format!("{} windows", panel_count()),
        );
        report
    } else {
        report
    };
    rig.check(
        "ask: recent work from another app is found, labelled by app and title",
        report.as_ref().is_some_and(|report| {
            report.hits.iter().any(|hit| {
                hit.excerpt.contains("Tuesday 9 April")
                    && hit.label.contains("Chrome")
                    && hit.label.contains("Calendar")
            })
        }),
        format!("{report:?}"),
    );
    leave(rig, window);
    rig.apply(Setting::RecentWork(false));
}

fn same_window_twice(rig: &mut Rig) {
    let question = "quarterly offsite planning dinner";
    let mut window = press_ask(rig);
    let mut first = window.and_then(|window| submit(rig, window, question));
    if first.is_none() {
        leave(rig, window);
        window = press_ask(rig);
        first = window.and_then(|window| submit(rig, window, question));
    }
    leave(rig, window);
    let Some(known) = first
        .as_ref()
        .and_then(|report| report.hits.first().cloned())
    else {
        rig.check(
            "ask: the page is found",
            false,
            format!("window {window:?}, report {first:?}"),
        );
        return;
    };
    rig.inbox.post(Inbound::Seen(Glimpse {
        app: known.app.clone(),
        title: known.title.clone(),
        text: known.excerpt.clone(),
        at: Instant::now(),
        window: 0,
    }));
    rig.settle(Duration::from_millis(500));
    let window = press_ask(rig);
    let report = window.and_then(|window| submit(rig, window, question));
    rig.check(
        "ask: a window that is in recent work and on screen shows once",
        report.as_ref().is_some_and(|report| {
            report
                .hits
                .iter()
                .filter(|hit| hit.excerpt == known.excerpt && hit.title == known.title)
                .count()
                == 1
        }),
        format!("{report:?}"),
    );
    leave(rig, window);
}
