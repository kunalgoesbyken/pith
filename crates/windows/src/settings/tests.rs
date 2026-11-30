use super::model::read;
use super::*;
use crate::control::messages::WM_RECORDED;
use crate::ui::{self, Theme, force_dark_theme};
use pith_core::{Chord, KeyAction, Length, PauseSpan, Suggestions};
use windows::Win32::Foundation::{LPARAM, RECT, WPARAM};
use windows::Win32::UI::Controls::BST_CHECKED;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F9;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

fn open(config: &Config) -> SettingsWindow {
    let overview = Overview {
        status: "Ready".into(),
        ..Overview::default()
    };
    SettingsWindow::open(config, ModelPreset::Standard, &overview).unwrap()
}

fn id_of(name: &str) -> i32 {
    read(|model| {
        let found = model
            .layout
            .controls
            .iter()
            .find(|placed| placed.item.name == name);
        found.map(|placed| placed.id)
    })
    .flatten()
    .unwrap_or_else(|| panic!("no control named {name}"))
}

fn control(window: &SettingsWindow, name: &str) -> HWND {
    unsafe { GetDlgItem(Some(window.hwnd), id_of(name)) }.unwrap_or_default()
}

fn click(window: &SettingsWindow, name: &str) {
    send(control(window, name), BM_CLICK, 0, 0);
}

fn checked(window: &SettingsWindow, name: &str) -> bool {
    send(control(window, name), BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize
}

fn with_apps(apps: &[&str]) -> Config {
    Config {
        blocked_apps: apps.iter().map(|app| app.to_string()).collect(),
        ..Config::default()
    }
}

#[test]
fn home_controls_reflect_the_config_and_emit_matching_events() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    assert!(checked(&window, "Suggest as I type"));
    take_events();
    click(&window, "Suggest as I type");
    click(&window, "Pause for 15 min");
    assert!(!checked(&window, "Suggest as I type"));
    click(&window, "Change shortcuts");
    assert_eq!(
        take_events(),
        [
            UiEvent::Apply(Setting::Enabled(false)),
            UiEvent::Command(TrayCommand::Pause(PauseSpan::Minutes(15))),
        ]
    );
    assert_eq!(read(|model| model.page), Some(Page::Shortcuts));
}

#[test]
fn choices_select_one_segment_and_apply_their_setting() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::General);
    take_events();
    click(&window, "Fewer");
    click(&window, "Short");
    click(&window, "Only when I ask");
    click(&window, "Everything");
    assert_eq!(
        take_events(),
        [
            UiEvent::Apply(Setting::Suggestions(Suggestions::Fewer)),
            UiEvent::Apply(Setting::Length(Length::Short)),
            UiEvent::Apply(Setting::TriggerMode(pith_core::TriggerMode::Manual)),
            UiEvent::Apply(Setting::TabAccepts(pith_core::TabAccepts::All)),
        ]
    );
    assert!(!checked(&window, "A phrase"));
    assert!(checked(&window, "Everything"));
    assert!(checked(&window, "Fewer"));
    assert!(checked(&window, "Short"));
    assert!(checked(&window, "Only when I ask"));
    assert!(!checked(&window, "As I type"));
}

#[test]
fn a_recorded_key_rebinds_and_a_taken_key_explains_itself() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::Shortcuts);
    take_events();
    click(&window, "Keep the suggestion: Tab");
    assert_eq!(
        read(|model| model.recording),
        Some(Some((KeyAction::Accept, 0)))
    );
    send(window.hwnd, WM_RECORDED, 0, VK_F9.0 as isize);
    assert_eq!(
        take_events(),
        [UiEvent::Apply(Setting::Bind(
            KeyAction::Accept,
            0,
            Some(Chord::parse("F9").unwrap())
        ))]
    );
    click(&window, "Keep one word: Shift+Tab");
    send(window.hwnd, WM_RECORDED, 0, VK_F9.0 as isize);
    assert_eq!(take_events(), []);
    let notice = read(|model| model.notice.clone()).flatten();
    assert!(notice.is_some_and(|text| text.ends_with('.')));
}

#[test]
fn an_app_rule_is_removed_by_its_own_button() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&with_apps(&["Slack", "\u{540d}\u{524d}"]));
    window.show_page(Page::Apps);
    take_events();
    click(&window, "Turn Pith on in \u{540d}\u{524d}");
    assert_eq!(
        take_events(),
        [UiEvent::Apply(Setting::Unblock("\u{540d}\u{524d}".into()))]
    );
    assert!(read(|model| model.config.blocked_apps == ["Slack"]).unwrap());
}

#[test]
fn refresh_follows_the_config_and_the_overview() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    take_events();
    let mut overview = Overview::default();
    overview.stats.today.shown = 3;
    let config = Config {
        enabled: false,
        ..Config::default()
    };
    window.refresh(&config, &overview);
    assert!(!checked(&window, "Suggest as I type"));
    assert_eq!(read(|model| model.overview.stats.today.shown), Some(3));
    assert_eq!(take_events(), []);
}

#[test]
fn closing_reports_once_and_drop_is_safe_after_close() {
    let _ui = ui::one_window_at_a_time();
    for (message, wparam) in [(WM_CLOSE, 0), (WM_COMMAND, IDCANCEL.0 as usize)] {
        let window = open(&Config::default());
        take_events();
        send(window.hwnd, message, wparam, 0);
        assert!(!window.is_open(), "{message}");
        assert_eq!(take_events(), [UiEvent::Closed], "{message}");
        drop(window);
        assert_eq!(take_events(), [], "{message}");
    }
}

#[test]
fn a_dpi_change_rescales_the_window() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    let mut before = RECT::default();
    unsafe {
        let _ = GetWindowRect(window.hwnd, &mut before);
    }
    let suggested = RECT {
        right: ui::width(before) * 2,
        bottom: ui::height(before) * 2,
        ..before
    };
    send(
        window.hwnd,
        WM_DPICHANGED,
        192 | (192 << 16),
        &suggested as *const RECT as isize,
    );
    assert_eq!(read(|model| model.scale.0), Some(192));
    let mut after = RECT::default();
    unsafe {
        let _ = GetWindowRect(window.hwnd, &mut after);
    }
    assert!(ui::width(after) > ui::width(before));
}

#[test]
fn an_immersive_color_change_rethemes_the_window() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    for dark in [true, false] {
        force_dark_theme(Some(dark));
        send(
            window.hwnd,
            WM_SETTINGCHANGE,
            0,
            w!("ImmersiveColorSet").as_ptr() as isize,
        );
        assert_eq!(read(|model| model.theme), Some(Theme::detect()));
    }
    force_dark_theme(None);
}

#[test]
fn a_rival_row_appears_only_when_set() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    let rows = || read(|model| model.layout.controls.len()).unwrap();
    let plain = rows();
    window.set_rival(Some(Rival::TextSuggestions));
    assert_eq!(rows(), plain + 1);
    click(&window, "Review");
    assert_eq!(take_events(), [UiEvent::OpenTypingSettings]);
    window.set_rival(Some(Rival::App("Lightkey")));
    assert_eq!(rows(), plain);
    window.set_rival(None);
    assert_eq!(rows(), plain);
}

#[test]
fn every_control_fits_inside_the_pane_without_overlapping() {
    let _ui = ui::one_window_at_a_time();
    let config = with_apps(&["a", "b", "c", "d"]);
    for page in Page::ALL {
        let window = open(&config);
        window.show_page(page);
        for dpi in [96, 144, 192] {
            send(
                window.hwnd,
                WM_DPICHANGED,
                dpi | (dpi << 16),
                &RECT {
                    right: 1600,
                    bottom: 1200,
                    ..Default::default()
                } as *const RECT as isize,
            );
            let (controls, width) = read(|model| {
                let floor = model.scale.px(layout::MIN_CLIENT.0);
                (model.layout.controls.clone(), model.viewport.0.max(floor))
            })
            .unwrap();
            for (index, placed) in controls.iter().enumerate() {
                let bounds = placed.bounds;
                assert!(bounds.left >= 0 && bounds.right <= width, "{page:?} {dpi}");
                for other in &controls[index + 1..] {
                    let apart = bounds.right <= other.bounds.left
                        || other.bounds.right <= bounds.left
                        || bounds.bottom <= other.bounds.top
                        || other.bounds.bottom <= bounds.top;
                    assert!(
                        apart,
                        "{} and {} overlap on {page:?} at {dpi}",
                        placed.id, other.id
                    );
                }
            }
        }
    }
}

fn typed_in(window: &SettingsWindow, name: &str, text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let _ = SetWindowTextW(control(window, name), windows::core::PCWSTR(text.as_ptr()));
    }
}

fn typed_text(window: &SettingsWindow, name: &str) -> String {
    ui::field::text(control(window, name))
}

#[test]
fn the_about_page_saves_typed_facts_and_reviews_pasted_memories_before_adding() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    take_events();
    typed_in(
        &window,
        "Your facts",
        "I live in Bengaluru\r\n\r\ni live in bengaluru\r\nMy manager is Priya",
    );
    typed_in(
        &window,
        "Pasted memories",
        "```\r\n[2025-03-01] - Lives in Mumbai\r\n- Likes tea\r\n```",
    );
    click(&window, "Review");
    assert_eq!(
        typed_text(&window, "Your facts"),
        "I live in Bengaluru\r\n\r\ni live in bengaluru\r\nMy manager is Priya"
    );
    assert_eq!(
        read(|model| model.review.clone().map(|review| review.lines)).flatten(),
        Some(vec!["Lives in Mumbai".to_string(), "Likes tea".to_string()])
    );
    assert_eq!(take_events(), []);
    click(&window, "Skip Likes tea");
    click(&window, "Add 1 line");
    assert_eq!(
        take_events(),
        [UiEvent::AddAbout(vec!["Lives in Mumbai".to_string()])]
    );
    assert_eq!(typed_text(&window, "Pasted memories"), "");
    click(&window, "Save");
    assert_eq!(
        take_events(),
        [UiEvent::SaveAbout(
            "I live in Bengaluru\nMy manager is Priya".to_string()
        )]
    );
}

#[test]
fn a_refresh_does_not_overwrite_what_is_being_typed_but_new_saved_facts_replace_it() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    typed_in(&window, "Your facts", "half typed");
    let config = Config::default();
    let noticed = Overview {
        about: AboutView {
            lines: Vec::new(),
            noticed: vec!["Sign-off: Best, Kunal".to_string()],
        },
        ..Overview::default()
    };
    window.refresh(&config, &noticed);
    assert_eq!(typed_text(&window, "Your facts"), "half typed");
    click(&window, "Keep Best, Kunal");
    assert_eq!(
        take_events().last(),
        Some(&UiEvent::KeepNoticed("Sign-off: Best, Kunal".to_string()))
    );
    let saved = Overview {
        about: AboutView {
            lines: vec!["Sign-off: Best, Kunal".to_string()],
            noticed: Vec::new(),
        },
        ..Overview::default()
    };
    window.refresh(&config, &saved);
    assert_eq!(typed_text(&window, "Your facts"), "Sign-off: Best, Kunal");
}

#[test]
fn a_save_that_would_drop_a_line_is_refused_and_keeps_the_text_until_it_is_fixed() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    take_events();
    let long = "x".repeat(pith_core::MAX_LINE_CHARS + 1);
    let text = format!("short fact\r\n{long}");
    typed_in(&window, "Your facts", &text);
    click(&window, "Save");
    assert_eq!(take_events(), []);
    assert_eq!(typed_text(&window, "Your facts"), text);
    let note = read(|model| model.notice.clone()).flatten().unwrap();
    assert!(note.starts_with("Not saved."), "{note}");
    typed_in(&window, "Your facts", "short fact");
    click(&window, "Save");
    assert_eq!(
        take_events(),
        [UiEvent::SaveAbout("short fact".to_string())]
    );
    assert_eq!(read(|model| model.notice.clone()).flatten(), None);
}
