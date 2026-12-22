use std::path::PathBuf;

use pith_core::{Config, Model, Reach, Transfer};
use pith_windows::{Controls, Onboarding, OnboardingEvent, OnboardingStep, Outcome};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, IsWindowEnabled, SetFocus, VIRTUAL_KEY, VK_ESCAPE, VK_RETURN, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::common::window_title;
use crate::harness::edit::get_text;
use crate::harness::rig::Report;
use crate::harness::window::ES_MULTILINE;

fn shown(hwnd: HWND) -> bool {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0 }
}

fn onboarding_flow(marker: PathBuf) -> usize {
    let mut report = Report {
        passed: 0,
        failed: 0,
    };
    let mut window = Onboarding::create(
        marker.clone(),
        false,
        &Reach::ThisPc,
        &Config::default().keymap(),
    )
    .expect("onboarding window");
    let controls = window.controls();
    report.check(
        "onboarding starts quiet",
        window_title(controls.status) == "Starting Pith"
            && !shown(controls.progress)
            && !shown(controls.practice)
            && !unsafe { IsWindowEnabled(controls.done).as_bool() },
        window_title(controls.status),
    );
    window.event(OnboardingEvent::Progress(Transfer::new(150, 400)));
    let position = window.step().permille();
    report.check(
        "onboarding shows download progress",
        shown(controls.progress)
            && position == Some(375)
            && window_title(controls.status).starts_with("Downloading the model: ")
            && window_title(controls.status).ends_with("MB"),
        format!("{} at {position:?}", window_title(controls.status)),
    );
    window.event(OnboardingEvent::Progress(Transfer::new(400, 400)));
    report.check(
        "onboarding checks the finished download before loading",
        window_title(controls.status).starts_with("Checking the download")
            && shown(controls.progress),
        window_title(controls.status),
    );
    window.event(OnboardingEvent::Loading);
    report.check(
        "onboarding reports loading",
        window.step() == OnboardingStep::Loading
            && window_title(controls.status) == "Loading the model"
            && !shown(controls.progress),
        window_title(controls.status),
    );
    window.event(OnboardingEvent::Ready);
    let seeded = get_text(controls.practice.0 as isize);
    report.check(
        "onboarding opens the practice box with a sentence start",
        window_title(controls.status) == "Model ready"
            && shown(controls.practice)
            && unsafe { IsWindowEnabled(controls.practice).as_bool() }
            && !seeded.is_empty()
            && !seeded.ends_with(char::is_whitespace),
        seeded.clone(),
    );
    let keys = window_title(controls.keys);
    report.check(
        "onboarding lists the keys",
        ["Tab", "Shift+Tab", "Esc"]
            .iter()
            .all(|key| keys.contains(key)),
        keys,
    );
    let style = unsafe { GetWindowLongPtrW(controls.practice, GWL_STYLE) } as u32;
    report.check(
        "practice box is multi-line",
        style & ES_MULTILINE != 0,
        format!("{style:#x}"),
    );
    report.check(
        "polling before Done stays pending without a marker",
        window.poll() == Outcome::Pending && !marker.exists(),
        format!("{:?}", window.step()),
    );
    report.check(
        "a copy that is not installed is never offered start at sign-in",
        window.start_choice().is_none() && !shown(controls.start),
        format!("{:?}", window.start_choice()),
    );
    window.offer_start(true);
    report.check(
        "an installed copy is offered start at sign-in, already on",
        window.start_choice() == Some(true) && shown(controls.start),
        format!("{:?}", window.start_choice()),
    );
    unsafe {
        SendMessageW(controls.start, BM_CLICK, None, None);
    }
    report.check(
        "one click on the choice turns it off",
        window.start_choice() == Some(false),
        format!("{:?}", window.start_choice()),
    );
    unsafe {
        SendMessageW(controls.done, BM_CLICK, None, None);
    }
    let outcome = window.poll();
    report.check(
        "done writes the marker and finishes",
        outcome == Outcome::Finished && marker.exists() && !shown(controls.window),
        format!("{outcome:?}"),
    );
    drop(window);
    report.failed
}

fn onboarding_failure() -> usize {
    let mut report = Report {
        passed: 0,
        failed: 0,
    };
    let marker = std::env::temp_dir().join("pith-e2e-onboarding-failed");
    let mut window = Onboarding::create(
        marker.clone(),
        false,
        &Reach::ThisPc,
        &Config::default().keymap(),
    )
    .expect("onboarding window");
    let controls = window.controls();
    let affinity = |window: &Onboarding| {
        let mut found = 0u32;
        unsafe {
            let _ = GetWindowDisplayAffinity(window.controls().window, &mut found);
        }
        found
    };
    window.hide_from_capture(true);
    let hidden = affinity(&window);
    window.hide_from_capture(false);
    let shown_again = affinity(&window);
    report.check(
        "the welcome window follows hide from capture: excluded when on, visible when off",
        hidden == 0x11 && shown_again == 0,
        format!("{hidden:#x} then {shown_again:#x}"),
    );
    window.event(OnboardingEvent::Failed("offline & retry".into()));
    report.check(
        "onboarding shows a startup failure",
        window_title(controls.status).contains("offline & retry")
            && !shown(controls.practice)
            && unsafe { IsWindowEnabled(controls.done).as_bool() },
        window_title(controls.status),
    );
    report.check(
        "the failed window offers Retry and a way to use a model file",
        window_title(controls.done) == "Retry" && shown(controls.file),
        window_title(controls.done),
    );
    unsafe {
        SendMessageW(controls.done, BM_CLICK, None, None);
    }
    report.check(
        "Retry asks the app to try again and starts over",
        window.poll() == Outcome::Retry
            && window.step() == OnboardingStep::Preparing
            && window_title(controls.done) == "Done"
            && !shown(controls.file),
        format!("{:?}", window.step()),
    );
    window.event(OnboardingEvent::Close);
    report.check(
        "closing after failure still writes the marker so the window does not return",
        window.poll() == Outcome::Closed && marker.exists(),
        format!("{:?}", window.step()),
    );
    let notice = Model::Failed("offline & retry".into()).welcome_closed_notice();
    report.check(
        "closing the welcome window with a failed model shows the failure notice that points to Retry",
        notice.contains("could not") && notice.contains("Retry") && !notice.contains("still getting"),
        notice.to_string(),
    );
    let _ = std::fs::remove_file(&marker);
    report.failed
}

fn pressed(controls: Controls, target: HWND, key: VIRTUAL_KEY) -> bool {
    let message = MSG {
        hwnd: target,
        message: WM_KEYDOWN,
        wParam: WPARAM(key.0 as usize),
        lParam: LPARAM(1),
        ..Default::default()
    };
    unsafe { IsDialogMessageW(controls.window, &message) }.as_bool()
}

fn focused(hwnd: HWND) -> bool {
    unsafe { GetFocus() == hwnd }
}

fn keyboard_only(marker: PathBuf) -> usize {
    let mut report = Report {
        passed: 0,
        failed: 0,
    };
    let _ = std::fs::remove_file(&marker);
    let keymap = Config::default().keymap();
    let mut window =
        Onboarding::create(marker.clone(), true, &Reach::ThisPc, &keymap).expect("onboarding");
    let controls = window.controls();
    window.event(OnboardingEvent::Ready);
    unsafe {
        let _ = SetFocus(Some(controls.practice));
    }
    report.check(
        "keyboard: the practice box has focus once the model is ready",
        focused(controls.practice),
        String::new(),
    );
    pressed(controls, controls.practice, VK_RETURN);
    report.check(
        "keyboard: Enter in the practice box stays in the box and does not press Done",
        focused(controls.practice) && window.poll() == Outcome::Pending,
        format!("{:?}", window.step()),
    );
    report.check(
        "keyboard: Esc in the practice box does not close the window",
        {
            pressed(controls, controls.practice, VK_ESCAPE);
            window.poll() == Outcome::Pending && !marker.exists()
        },
        format!("{:?}", window.step()),
    );
    let seeded = get_text(controls.practice.0 as isize);
    let moved = pressed(controls, controls.practice, VK_TAB);
    let typed = get_text(controls.practice.0 as isize);
    report.check(
        "keyboard: Tab leaves the practice box for Done and types nothing",
        moved && focused(controls.done) && typed == seeded,
        format!(
            "handled {moved}, on Done {}, text {seeded:?} then {typed:?}",
            focused(controls.done)
        ),
    );
    let again = pressed(controls, controls.done, VK_TAB);
    report.check(
        "keyboard: Tab from Done comes back to the practice box",
        again && focused(controls.practice),
        format!("handled {again}"),
    );
    pressed(controls, controls.practice, VK_TAB);
    let entered = pressed(controls, controls.done, VK_RETURN);
    let outcome = window.poll();
    report.check(
        "keyboard: Enter on Done finishes and writes the marker",
        entered && outcome == Outcome::Finished && marker.exists(),
        format!("handled {entered}, {outcome:?}"),
    );
    drop(window);
    let _ = std::fs::remove_file(&marker);

    let mut window =
        Onboarding::create(marker.clone(), true, &Reach::ThisPc, &keymap).expect("onboarding");
    let controls = window.controls();
    window.event(OnboardingEvent::Failed("offline".into()));
    let reached = pressed(controls, controls.window, VK_TAB);
    report.check(
        "keyboard: Tab reaches Retry after a failed start",
        reached && focused(controls.done) && window_title(controls.done) == "Retry",
        format!("handled {reached}, {}", window_title(controls.done)),
    );
    pressed(controls, controls.done, VK_RETURN);
    report.check(
        "keyboard: Enter on Retry asks the app to try again",
        window.poll() == Outcome::Retry && window.step() == OnboardingStep::Preparing,
        format!("{:?}", window.step()),
    );
    pressed(controls, controls.done, VK_RETURN);
    report.check(
        "keyboard: Enter while the model is still preparing does nothing",
        window.poll() == Outcome::Pending && !marker.exists(),
        format!("{:?}", window.step()),
    );
    pressed(controls, controls.done, VK_ESCAPE);
    let outcome = window.poll();
    report.check(
        "keyboard: Esc outside the practice box closes the window and writes the marker",
        outcome == Outcome::Closed && marker.exists(),
        format!("{outcome:?}"),
    );
    drop(window);
    let _ = std::fs::remove_file(&marker);
    report.failed
}

pub(crate) fn onboarding_checks() -> usize {
    let marker = std::env::temp_dir().join("pith-e2e-onboarded");
    let _ = std::fs::remove_file(&marker);
    let flow = marker.clone();
    let failed = std::thread::spawn(move || {
        onboarding_flow(flow.clone()) + onboarding_failure() + keyboard_only(flow)
    })
    .join()
    .unwrap_or(1);
    let _ = std::fs::remove_file(&marker);
    failed
}
