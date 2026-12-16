use super::layout::Grip;
use super::model::{Effect, Model, read};
use super::*;
use crate::settings::messages::{WM_CLICKED, WM_RECORDED};
use crate::ui::{self, Theme, force_dark_theme};
use pith_core::{Chord, KeyAction, Length, MemoryKind, PauseSpan, Suggestions};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, COLOR_BTNFACE, GetDC, GetSysColor, GetUpdateRect, RDW_ALLCHILDREN, RDW_INVALIDATE,
    RDW_UPDATENOW, RedrawWindow, ReleaseDC, SRCCOPY, ValidateRect,
};
use windows::Win32::Graphics::Gdi::{GetObjectW, GetPixel, HGDIOBJ, LOGBRUSH};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    HUIANODE, UIA_CheckBoxControlTypeId, UIA_ControlTypePropertyId, UIA_RadioButtonControlTypeId,
    UIA_SelectionItemIsSelectedPropertyId, UIA_ToggleToggleStatePropertyId, UiaGetPropertyValue,
    UiaNodeFromHandle, UiaNodeRelease,
};
use windows::Win32::UI::Controls::{BST_CHECKED, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetCapture, GetFocus, ReleaseCapture, SetFocus, VK_F9, VK_SPACE,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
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

fn pump(window: &SettingsWindow) {
    let mut message = MSG::default();
    while unsafe {
        PeekMessageW(
            &mut message,
            Some(window.hwnd),
            WM_APP,
            WM_CLICKED,
            PM_REMOVE,
        )
    }
    .as_bool()
    {
        unsafe { DispatchMessageW(&message) };
    }
}

fn click(window: &SettingsWindow, name: &str) {
    send(control(window, name), BM_CLICK, 0, 0);
    pump(window);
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

fn about_lines(window: &SettingsWindow, lines: &[&str]) {
    let overview = Overview {
        about: AboutView {
            lines: lines.iter().map(|line| line.to_string()).collect(),
            noticed: Vec::new(),
        },
        ..Overview::default()
    };
    window.refresh(&Config::default(), &overview);
}

#[test]
fn forgetting_one_about_line_saves_the_rest_and_the_last_one_saves_nothing() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    about_lines(
        &window,
        &[
            "I live in Bengaluru",
            "Save & Forget",
            "My manager is Priya",
        ],
    );
    take_events();
    click(&window, "Forget Save & Forget");
    assert_eq!(
        take_events(),
        [UiEvent::SaveAbout(
            "I live in Bengaluru\nMy manager is Priya".to_string()
        )]
    );
    assert_eq!(
        read(|model| model.overview.about.lines.clone()),
        Some(vec![
            "I live in Bengaluru".to_string(),
            "My manager is Priya".to_string()
        ])
    );
    click(&window, "Forget I live in Bengaluru");
    click(&window, "Forget My manager is Priya");
    assert_eq!(
        take_events(),
        [
            UiEvent::SaveAbout("My manager is Priya".to_string()),
            UiEvent::SaveAbout(String::new())
        ]
    );
}

#[test]
fn forgetting_a_line_keeps_facts_typed_but_not_saved_yet() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    about_lines(&window, &["I live in Bengaluru", "My manager is Priya"]);
    take_events();
    typed_in(
        &window,
        "Your facts",
        "I live in Bengaluru\r\nMy manager is Priya\r\nI like tea",
    );
    click(&window, "Forget My manager is Priya");
    assert_eq!(
        take_events(),
        [UiEvent::SaveAbout("I live in Bengaluru".to_string())]
    );
    let shown = typed_text(&window, "Your facts");
    let lines: Vec<&str> = shown
        .split(['\r', '\n'])
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(lines, ["I live in Bengaluru", "I like tea"]);
    about_lines(&window, &["I live in Bengaluru"]);
    typed_in(&window, "Your facts", "I live in Bengaluru");
    click(&window, "Forget I live in Bengaluru");
    assert_eq!(typed_text(&window, "Your facts"), "");
}

#[test]
fn the_sidebar_wordmark_sits_beside_the_mark_and_above_the_pages() {
    let _ui = ui::one_window_at_a_time();
    let _window = open(&Config::default());
    let home = id_of("Home");
    let (mark, (name, text), sidebar, first) = read(|model| {
        let layout = &model.layout;
        let first = layout.control(home).map(|placed| placed.bounds.top);
        (layout.brand, layout.wordmark.clone(), layout.sidebar, first)
    })
    .unwrap();
    assert_eq!(text, "Pith");
    assert!(mark.right <= name.left && name.right <= sidebar.right);
    assert!(name.bottom <= first.unwrap());
    let centers = (mark.top + mark.bottom, name.top + name.bottom);
    assert!((centers.0 - centers.1).abs() <= 1, "{mark:?} {name:?}");
}

const MAX_CAPTION_CHARS: usize = 220;
const BANNED_WORDS: [&str; 6] = [
    "logprob",
    "token",
    "inference",
    "gguf",
    "threshold",
    "latency",
];
const SEPARATOR_DOT: char = '\u{b7}';
const LONG_STATUS: &str = "Error: the model could not be loaded because the file on this PC looks damaged, so Pith could not start suggesting text in any app";

struct PageText {
    page: Page,
    headings: Vec<String>,
    captions: Vec<String>,
    all: Vec<String>,
}

fn sample_overview() -> Overview {
    Overview {
        status: "Ready".into(),
        about: AboutView {
            lines: vec!["I live in Bengaluru".into()],
            noticed: vec!["Sign-off: Best, Kunal".into()],
        },
        style: vec![StyleLine {
            app: "Slack".into(),
            text: "Thanks for the update.".into(),
        }],
        ..Overview::default()
    }
}

fn configs() -> Vec<Config> {
    vec![
        Config::default(),
        Config {
            blocked_apps: vec!["Slack".into()],
            allowed_apps: vec!["Code".into()],
            ..Config::default()
        },
        Config {
            remote_url: Some("https://api.example.com/v1".into()),
            ..Config::default()
        },
    ]
}

fn built(page: Page, config: &Config, overview: &Overview) -> layout::Layout {
    let mut model = Model::new(
        (config, ModelPreset::Standard),
        overview,
        (Theme::detect(), ui::Scale(96)),
        layout::DEFAULT_CLIENT,
    );
    model.page = page;
    layout::build(&model)
}

fn texts_of(page: Page, layout: &layout::Layout) -> PageText {
    let mut text = PageText {
        page,
        headings: Vec::new(),
        captions: Vec::new(),
        all: Vec::new(),
    };
    for block in &layout.blocks {
        match block {
            layout::Block::Title(_, line)
            | layout::Block::Lead(_, line)
            | layout::Block::Note(_, line, _) => text.all.push(line.clone()),
            layout::Block::Heading(_, line) => {
                text.headings.push(line.clone());
                text.all.push(line.clone());
            }
            layout::Block::List(rows) => {
                for row in rows {
                    let caption = row.caption.iter().map(|(_, line, _)| line);
                    text.captions.extend(caption.clone().cloned());
                    let others = row.title.iter().map(|(_, line)| line);
                    let marks = row
                        .status
                        .iter()
                        .chain(row.value.iter())
                        .map(|(_, line)| line);
                    text.all.extend(caption.chain(others).chain(marks).cloned());
                }
            }
            layout::Block::Keys(_, columns) => {
                text.all
                    .extend(columns.iter().map(|(_, line)| line.clone()));
            }
            layout::Block::Card(_) | layout::Block::Rule(_) => {}
        }
    }
    text.all.extend(
        layout
            .controls
            .iter()
            .map(|placed| placed.item.label.clone()),
    );
    text
}

fn every_page_text() -> Vec<PageText> {
    let _ui = ui::one_window_at_a_time();
    let overviews = [sample_overview(), Overview::default()];
    let mut found = Vec::new();
    for config in configs() {
        for overview in &overviews {
            for page in Page::ALL {
                let layout = built(page, &config, overview);
                found.push(texts_of(page, &layout));
            }
        }
    }
    found
}

#[test]
fn the_words_on_every_page_are_plain_and_never_joined_by_a_dot() {
    for text in every_page_text() {
        for line in &text.all {
            assert!(!line.contains(SEPARATOR_DOT), "{:?}: {line}", text.page);
            let lower = line.to_lowercase();
            for word in BANNED_WORDS {
                assert!(!lower.contains(word), "{:?}: {line}", text.page);
            }
        }
    }
}

#[test]
fn a_caption_is_short_enough_to_read_in_a_glance() {
    for text in every_page_text() {
        for caption in &text.captions {
            let length = caption.chars().count();
            assert!(
                length <= MAX_CAPTION_CHARS,
                "{:?}: {length} characters: {caption}",
                text.page
            );
        }
    }
}

#[test]
fn a_heading_never_repeats_the_page_title() {
    for text in every_page_text() {
        let title = text.page.label();
        for heading in &text.headings {
            assert_ne!(heading, title, "{:?}", text.page);
            assert!(
                !title.starts_with(heading.as_str()),
                "{:?}: {heading}",
                text.page
            );
        }
    }
}

#[test]
fn the_ghost_opacity_reads_as_a_percent() {
    let _ui = ui::one_window_at_a_time();
    let layout = built(Page::General, &Config::default(), &Overview::default());
    let values: Vec<String> = layout
        .blocks
        .iter()
        .filter_map(|block| match block {
            layout::Block::List(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(|row| row.value.as_ref().map(|(_, text)| text.clone()))
        .collect();
    assert_eq!(values, [format!("{}%", Config::default().ghost_opacity)]);
}

#[test]
fn a_long_status_wraps_inside_the_home_banner_instead_of_being_cut() {
    let _ui = ui::one_window_at_a_time();
    let overview = Overview {
        status: LONG_STATUS.into(),
        ..Overview::default()
    };
    let layout = built(Page::Home, &Config::default(), &overview);
    let lead = layout.blocks.iter().find_map(|block| match block {
        layout::Block::Lead(bounds, _) => Some(*bounds),
        _ => None,
    });
    let bounds = lead.expect("the banner has a lead line");
    let one_line = ui::Scale(96).px(ui::Role::Body.line());
    assert!(ui::height(bounds) > one_line, "{bounds:?}");
}

fn memory_line(kind: MemoryKind, text: &str, app: &str, title: &str) -> MemoryLine {
    MemoryLine {
        kind,
        text: text.into(),
        app: app.into(),
        title: title.into(),
        when: "today".into(),
    }
}

fn has_control(name: &str) -> bool {
    read(|model| {
        model
            .layout
            .controls
            .iter()
            .any(|placed| placed.item.name == name)
    })
    .unwrap_or(false)
}

const KICKOFF: &str = "The offsite kickoff is on Thursday at three.";
const CATERING: &str = "The catering quote came to a fair price.";

#[test]
fn the_memory_page_lists_filters_and_forgets_items_and_apps() {
    let _ui = ui::one_window_at_a_time();
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(vec![
                memory_line(MemoryKind::Wrote, KICKOFF, "Outlook", "Re: Q3 offsite"),
                memory_line(MemoryKind::Saw, CATERING, "Chrome", "Quote"),
            ]),
            meaning: MeaningView::Failed("No internet.".into()),
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        memory_meaning: true,
        memory_skip_apps: vec!["Banking".into()],
        memory_unused_apps: vec!["Chrome".into(), "Slack".into()],
        ..Config::default()
    };
    let window = SettingsWindow::open(&config, ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Memory);
    take_events();
    click(&window, &format!("Delete {KICKOFF}"));
    click(&window, "Remember from Outlook");
    click(&window, "Remember from Banking");
    click(&window, "Use memory in Outlook");
    click(&window, "Use memory in Chrome");
    click(&window, "Use memory in Slack");
    click(&window, "Retry");
    click(&window, "Forget everything");
    assert_eq!(
        take_events(),
        [
            UiEvent::ForgetMemory(KICKOFF.to_string()),
            UiEvent::Apply(Setting::MemorySkip("Outlook".into())),
            UiEvent::Apply(Setting::MemoryUnskip("Banking".into())),
            UiEvent::Apply(Setting::MemoryUnuse("Outlook".into())),
            UiEvent::Apply(Setting::MemoryReuse("Chrome".into())),
            UiEvent::Apply(Setting::MemoryReuse("Slack".into())),
            UiEvent::RetryMeaning,
            UiEvent::ForgetAllMemory,
        ]
    );
    typed_in(&window, "Search memory", "CATERING quote");
    assert_eq!(
        read(|model| model.memory_query.clone()).as_deref(),
        Some("CATERING quote")
    );
    assert!(has_control(&format!("Delete {CATERING}")));
    assert!(!has_control(&format!("Delete {KICKOFF}")));
    typed_in(&window, "Search memory", "nothing like this");
    assert!(!has_control(&format!("Delete {CATERING}")));
    window.show_page(Page::General);
    window.show_page(Page::Memory);
    assert_eq!(
        read(|model| model.memory_query.clone()).as_deref(),
        Some("")
    );
    assert!(has_control(&format!("Delete {CATERING}")));
}

fn memory_item<'a>(layout: &'a layout::Layout, name: &str) -> Vec<&'a layout::Item> {
    layout
        .controls
        .iter()
        .map(|placed| &placed.item)
        .filter(|item| item.name == name)
        .collect()
}

#[test]
fn every_app_on_the_memory_page_has_both_switches_once_whichever_list_it_is_in() {
    let _ui = ui::one_window_at_a_time();
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(vec![
                memory_line(MemoryKind::Wrote, KICKOFF, "Outlook", ""),
                memory_line(MemoryKind::Saw, CATERING, "outlook", "Quote"),
            ]),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        memory_skip_apps: vec!["outlook.exe".into(), "Banking".into()],
        memory_unused_apps: vec!["OUTLOOK".into(), "Slack".into()],
        ..Config::default()
    };
    let layout = built(Page::Memory, &config, &overview);
    for (app, remembered, used) in [
        ("Outlook", false, false),
        ("Banking", false, true),
        ("Slack", true, false),
    ] {
        for (name, on) in [
            (format!("Remember from {app}"), remembered),
            (format!("Use memory in {app}"), used),
        ] {
            let found = memory_item(&layout, &name);
            assert_eq!(found.len(), 1, "{name}");
            assert_eq!(found[0].checked, on, "{name}");
        }
    }
    let titles = list_rows(&layout)
        .iter()
        .filter(|row| {
            row.title
                .as_ref()
                .is_some_and(|(_, text)| text.ends_with("Outlook"))
        })
        .count();
    assert_eq!(titles, 2);
}

#[test]
fn the_export_button_is_off_with_nothing_saved_and_opens_the_picker_otherwise() {
    let _ui = ui::one_window_at_a_time();
    let config = Config::default();
    let empty = built(Page::Memory, &config, &Overview::default());
    let [button] = memory_item(&empty, "Export memory")[..] else {
        panic!("no export button");
    };
    assert!(!button.enabled);
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(vec![memory_line(MemoryKind::Wrote, KICKOFF, "Outlook", "")]),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let full = built(Page::Memory, &config, &overview);
    let [button] = memory_item(&full, "Export memory")[..] else {
        panic!("no export button");
    };
    assert!(button.enabled);
    assert_eq!(button.action, action::Action::ChooseMemoryExport);
    let captions = texts_of(Page::Memory, &full).captions;
    assert!(captions.iter().any(|line| line.contains("not encrypted")));
}

fn memory_page_of(
    lines: Vec<MemoryLine>,
    (skipped, unused): (&[&str], &[&str]),
) -> (layout::Layout, PageText) {
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(lines),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        memory_skip_apps: skipped.iter().map(|app| app.to_string()).collect(),
        memory_unused_apps: unused.iter().map(|app| app.to_string()).collect(),
        ..Config::default()
    };
    let layout = built(Page::Memory, &config, &overview);
    let text = texts_of(Page::Memory, &layout);
    (layout, text)
}

fn action_of(layout: &layout::Layout, name: &str) -> Option<action::Action> {
    memory_item(layout, name)
        .first()
        .map(|item| item.action.clone())
}

#[test]
fn the_memory_page_names_apps_plainly_and_still_sends_the_stem() {
    let _ui = ui::one_window_at_a_time();
    let (layout, text) = memory_page_of(
        vec![
            memory_line(MemoryKind::Wrote, KICKOFF, "ms-teams", "Chat | Priya"),
            memory_line(MemoryKind::Saw, CATERING, "zotero", ""),
        ],
        (&["outlook"], &["slack"]),
    );
    for (name, setting) in [
        (
            "Remember from Teams",
            Setting::MemorySkip("ms-teams".into()),
        ),
        ("Remember from Zotero", Setting::MemorySkip("zotero".into())),
        (
            "Remember from Outlook",
            Setting::MemoryUnskip("outlook".into()),
        ),
        (
            "Use memory in Teams",
            Setting::MemoryUnuse("ms-teams".into()),
        ),
        ("Use memory in Slack", Setting::MemoryReuse("slack".into())),
    ] {
        assert_eq!(
            action_of(&layout, name),
            Some(action::Action::Apply(setting)),
            "{name}"
        );
    }
    for raw in [
        "Remember from ms-teams",
        "Remember from zotero",
        "Use memory in ms-teams",
        "Use memory in slack",
    ] {
        assert_eq!(action_of(&layout, raw), None, "{raw}");
    }
    assert!(
        text.captions
            .iter()
            .any(|line| line == "Wrote in Teams: Chat | Priya, today")
    );
    assert!(
        text.captions
            .iter()
            .any(|line| line == "Seen in Zotero, today")
    );
}

#[test]
fn the_memory_search_finds_an_item_by_its_plain_name_or_its_stem() {
    let _ui = ui::one_window_at_a_time();
    let lines = vec![
        memory_line(MemoryKind::Wrote, KICKOFF, "ms-teams", "Chat"),
        memory_line(MemoryKind::Saw, CATERING, "explorer", "Downloads"),
    ];
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(lines),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        ..Config::default()
    };
    for (query, name) in [
        ("teams", KICKOFF),
        ("Teams", KICKOFF),
        ("ms-teams", KICKOFF),
        ("MS-TEAMS", KICKOFF),
        ("teams chat", KICKOFF),
        ("file explorer", CATERING),
        ("explorer", CATERING),
    ] {
        let mut model = Model::new(
            (&config, ModelPreset::Standard),
            &overview,
            (Theme::detect(), ui::Scale(96)),
            layout::DEFAULT_CLIENT,
        );
        model.page = Page::Memory;
        model.memory_query = query.into();
        let found = layout::build(&model);
        assert!(
            action_of(&found, &format!("Delete {name}")).is_some(),
            "{query}"
        );
        let other = if name == KICKOFF { CATERING } else { KICKOFF };
        assert!(
            action_of(&found, &format!("Delete {other}")).is_none(),
            "{query}"
        );
    }
}

fn by_message(button: HWND) {
    send(button, BM_CLICK, 0, 0);
}

fn by_mouse(button: HWND) {
    let at = (1 << 16) | 1;
    send(button, WM_LBUTTONDOWN, MK_LBUTTON.0 as usize, at);
    send(button, WM_LBUTTONUP, 0, at);
}

fn pressed_and_alive(window: &SettingsWindow, name: &str, press: fn(HWND)) -> bool {
    let button = control(window, name);
    press(button);
    let alive = unsafe { IsWindow(Some(button)) }.as_bool();
    pump(window);
    alive
}

#[test]
fn a_clicked_control_outlives_its_own_click() {
    let _ui = ui::one_window_at_a_time();
    for press in [by_message, by_mouse] {
        let window = open(&Config::default());
        assert!(pressed_and_alive(&window, "Change shortcuts", press));
        assert_eq!(read(|model| model.page), Some(Page::Shortcuts));
        drop(window);

        let window = open(&Config::default());
        window.show_page(Page::About);
        let long = "x".repeat(pith_core::MAX_LINE_CHARS + 1);
        typed_in(&window, "Your facts", &format!("short fact\r\n{long}"));
        assert!(pressed_and_alive(&window, "Save", press));
        let note = read(|model| model.notice.clone()).flatten().unwrap();
        assert!(note.starts_with("Not saved."), "{note}");
        drop(window);

        let window = open(&Config::default());
        window.show_page(Page::About);
        about_lines(&window, &["I live in Bengaluru", "My manager is Priya"]);
        take_events();
        assert!(pressed_and_alive(
            &window,
            "Forget My manager is Priya",
            press
        ));
        assert_eq!(
            take_events(),
            [UiEvent::SaveAbout("I live in Bengaluru".to_string())]
        );
        drop(window);

        let window = open(&Config::default());
        window.show_page(Page::About);
        typed_in(&window, "Pasted memories", "- Likes tea");
        assert!(pressed_and_alive(&window, "Review", press));
        assert_eq!(
            read(|model| model.review.clone().map(|review| review.lines)).flatten(),
            Some(vec!["Likes tea".to_string()])
        );
        drop(window);

        let window = open(&with_apps(&["Slack"]));
        window.show_page(Page::Apps);
        take_events();
        assert!(pressed_and_alive(&window, "Turn Pith on in Slack", press));
        assert_eq!(
            take_events(),
            [UiEvent::Apply(Setting::Unblock("Slack".into()))]
        );
        drop(window);
    }
}

const ERASE_PROBE: i32 = 8;

fn erased_color(hwnd: HWND) -> u32 {
    let buffer = ui::Buffer::new((ERASE_PROBE, ERASE_PROBE)).unwrap();
    assert_eq!(send(hwnd, WM_ERASEBKGND, buffer.memory.0 as usize, 0), 1);
    unsafe { GetPixel(buffer.memory, 1, 1) }.0
}

fn backdrop_of(id: i32) -> u32 {
    read(|model| {
        model
            .layout
            .control(id)
            .map(|placed| ui::colorref(placed.backdrop).0)
    })
    .flatten()
    .unwrap()
}

#[test]
fn erasing_paints_the_page_colour_for_the_window_and_each_kind_of_control() {
    let _ui = ui::one_window_at_a_time();
    for dark in [false, true] {
        force_dark_theme(Some(dark));
        let overview = Overview {
            stats: StatsView {
                today: pith_core::Counts {
                    shown: 1,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Overview::default()
        };
        let window =
            SettingsWindow::open(&Config::default(), ModelPreset::Standard, &overview).unwrap();
        let palette = Theme::detect().palette;
        assert_eq!(erased_color(window.hwnd), ui::colorref(palette.base).0);
        assert_eq!(
            erased_color(control(&window, "General")),
            backdrop_of(id_of("General"))
        );
        assert_eq!(
            erased_color(control(&window, "Suggest as I type")),
            backdrop_of(id_of("Suggest as I type"))
        );
        assert_eq!(
            erased_color(control(&window, "Pause for 15 min")),
            backdrop_of(id_of("Pause for 15 min"))
        );
        let tile_id = read(|model| {
            let tile = model
                .layout
                .controls
                .iter()
                .find(|placed| matches!(placed.item.face, layout::Face::Tile(_)));
            tile.map(|placed| placed.id)
        })
        .flatten()
        .unwrap();
        let tile = unsafe { GetDlgItem(Some(window.hwnd), tile_id) }.unwrap();
        assert_eq!(erased_color(tile), backdrop_of(tile_id));
        window.show_page(Page::Shortcuts);
        assert_eq!(
            erased_color(control(&window, "Keep the suggestion: Tab")),
            backdrop_of(id_of("Keep the suggestion: Tab"))
        );
        window.show_page(Page::General);
        let slider = child_of_class(&window, "PithSlider");
        assert_eq!(
            erased_color(slider),
            backdrop_of(unsafe { GetDlgCtrlID(slider) })
        );
        window.show_page(Page::Memory);
        let search = unsafe { GetDlgItem(Some(window.hwnd), layout::Field::Search.id()) }.unwrap();
        assert_eq!(erased_color(search), ui::colorref(palette.field).0);
    }
    force_dark_theme(None);
}

#[test]
fn erasing_follows_a_theme_change_while_the_window_is_open() {
    let _ui = ui::one_window_at_a_time();
    force_dark_theme(Some(false));
    let window = open(&Config::default());
    let light = erased_color(window.hwnd);
    force_dark_theme(Some(true));
    send(
        window.hwnd,
        WM_SETTINGCHANGE,
        0,
        w!("ImmersiveColorSet").as_ptr() as isize,
    );
    let dark = erased_color(window.hwnd);
    assert_ne!(light, dark);
    assert_eq!(dark, ui::colorref(Theme::detect().palette.base).0);
    force_dark_theme(None);
}

fn child_of_class(window: &SettingsWindow, class: &str) -> HWND {
    let mut wanted = (class.to_string(), HWND::default());
    unsafe extern "system" fn find(child: HWND, found: LPARAM) -> windows::core::BOOL {
        let (class, hit) = unsafe { &mut *(found.0 as *mut (String, HWND)) };
        let mut name = [0u16; 64];
        let length = unsafe { GetClassNameW(child, &mut name) } as usize;
        let same = String::from_utf16_lossy(&name[..length]) == *class;
        if same {
            *hit = child;
        }
        windows::core::BOOL::from(!same)
    }
    unsafe {
        let _ = EnumChildWindows(
            Some(window.hwnd),
            Some(find),
            LPARAM(&mut wanted as *mut (String, HWND) as isize),
        );
    }
    wanted.1
}

#[test]
fn a_control_missing_from_the_layout_is_erased_with_the_page_colour() {
    let _ui = ui::one_window_at_a_time();
    for dark in [false, true] {
        force_dark_theme(Some(dark));
        let window = open(&Config::default());
        let mut brush = LOGBRUSH::default();
        for message in [WM_CTLCOLORBTN, WM_CTLCOLORSTATIC] {
            let reply = send(window.hwnd, message, 0, window.hwnd.0 as isize);
            unsafe {
                GetObjectW(
                    HGDIOBJ(reply as _),
                    size_of::<LOGBRUSH>() as i32,
                    Some(&mut brush as *mut LOGBRUSH as *mut _),
                );
            }
            assert_eq!(
                brush.lbColor.0,
                ui::colorref(Theme::detect().palette.page).0
            );
        }
    }
    force_dark_theme(None);
}

const TOUCH_ID: usize = 0x544F_5543;
const PARKED: (i32, i32) = (-12000, 100);

#[derive(Default)]
struct Touches(Mutex<HashMap<isize, (usize, usize)>>);

impl Touches {
    fn of(&self, control: HWND) -> (usize, usize) {
        self.0
            .lock()
            .unwrap()
            .get(&(control.0 as isize))
            .copied()
            .unwrap_or_default()
    }

    fn total(&self) -> usize {
        self.0
            .lock()
            .unwrap()
            .values()
            .map(|(text, check)| text + check)
            .sum()
    }
}

unsafe extern "system" fn count_touches(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    touches: usize,
) -> LRESULT {
    let touches = unsafe { &*(touches as *const Touches) };
    let mut seen = touches.0.lock().unwrap();
    match message {
        WM_SETTEXT => seen.entry(hwnd.0 as isize).or_default().0 += 1,
        BM_SETCHECK => seen.entry(hwnd.0 as isize).or_default().1 += 1,
        _ => {}
    }
    drop(seen);
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

fn watch_every_control(window: &SettingsWindow, touches: &Touches) {
    let ids = read(|model| {
        model
            .layout
            .controls
            .iter()
            .map(|placed| placed.id)
            .collect()
    })
    .unwrap_or_else(Vec::<i32>::new);
    for id in ids {
        let control = unsafe { GetDlgItem(Some(window.hwnd), id) }.unwrap();
        unsafe {
            let _ = SetWindowSubclass(
                control,
                Some(count_touches),
                TOUCH_ID,
                touches as *const Touches as usize,
            );
        }
    }
}

fn show_parked(window: &SettingsWindow) {
    unsafe {
        let _ = SetWindowPos(
            window.hwnd,
            None,
            PARKED.0,
            PARKED.1,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(window.hwnd, SW_SHOWNOACTIVATE);
    }
    paint_everything(window);
}

fn paint_everything(window: &SettingsWindow) {
    unsafe {
        let _ = RedrawWindow(
            Some(window.hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
    }
}

fn waiting_to_paint(hwnd: HWND) -> bool {
    unsafe { GetUpdateRect(hwnd, None, false) }.as_bool()
}

fn anything_waiting_to_paint(window: &SettingsWindow) -> bool {
    let ids = read(|model| {
        model
            .layout
            .controls
            .iter()
            .map(|placed| placed.id)
            .collect()
    })
    .unwrap_or_else(Vec::<i32>::new);
    waiting_to_paint(window.hwnd)
        || ids
            .into_iter()
            .any(|id| waiting_to_paint(unsafe { GetDlgItem(Some(window.hwnd), id) }.unwrap()))
}

#[test]
fn a_relayout_with_nothing_changed_touches_no_control() {
    let _ui = ui::one_window_at_a_time();
    let touches = Touches::default();
    let window = open(&Config::default());
    watch_every_control(&window, &touches);
    super::window::relayout(window.hwnd);
    super::window::relayout(window.hwnd);
    assert_eq!(touches.total(), 0);
}

#[test]
fn a_changed_setting_touches_only_the_control_that_changed() {
    let _ui = ui::one_window_at_a_time();
    let touches = Touches::default();
    let window = open(&Config::default());
    watch_every_control(&window, &touches);
    click(&window, "Suggest as I type");
    assert_eq!(touches.of(control(&window, "Suggest as I type")).1, 1);
    assert_eq!(touches.of(control(&window, "Change shortcuts")), (0, 0));
    assert_eq!(touches.of(control(&window, "Pause for 15 min")), (0, 0));
}

#[test]
fn a_relayout_with_nothing_changed_repaints_nothing() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    show_parked(&window);
    assert!(!anything_waiting_to_paint(&window));
    super::window::relayout(window.hwnd);
    assert!(!anything_waiting_to_paint(&window));
}

#[test]
fn a_changed_tile_is_repainted_and_the_rest_of_the_page_is_not_asked_to_be() {
    let _ui = ui::one_window_at_a_time();
    let stats = |words| StatsView {
        today: pith_core::Counts {
            shown: 1,
            words,
            ..Default::default()
        },
        ..Default::default()
    };
    let overview = |words| Overview {
        stats: stats(words),
        ..Overview::default()
    };
    let window =
        SettingsWindow::open(&Config::default(), ModelPreset::Standard, &overview(3)).unwrap();
    show_parked(&window);
    window.refresh(&Config::default(), &overview(4));
    let tiles: Vec<i32> = read(|model| {
        model
            .layout
            .controls
            .iter()
            .filter(|placed| matches!(placed.item.face, layout::Face::Tile(_)))
            .map(|placed| placed.id)
            .collect()
    })
    .unwrap();
    assert!(!tiles.is_empty());
    assert!(
        tiles
            .iter()
            .any(|id| { waiting_to_paint(unsafe { GetDlgItem(Some(window.hwnd), *id) }.unwrap()) })
    );
    let nav = control(&window, "General");
    assert!(!waiting_to_paint(nav));
}

#[test]
fn an_erase_from_inside_our_own_paint_is_skipped_and_one_from_outside_draws_the_sidebar() {
    let _ui = ui::one_window_at_a_time();
    for dark in [false, true] {
        force_dark_theme(Some(dark));
        let window = open(&Config::default());
        let palette = Theme::detect().palette;
        for hwnd in [window.hwnd, control(&window, "General")] {
            assert_eq!(ui::while_painting(|| erased_color(hwnd)), 0);
        }
        assert_eq!(erased_color(window.hwnd), ui::colorref(palette.base).0);
        assert_ne!(palette.base, palette.page);
    }
    force_dark_theme(None);
}

#[test]
fn a_failed_paint_asks_the_window_to_paint_again_a_few_times_and_then_stops() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    show_parked(&window);
    let impossible = RECT {
        left: 0,
        top: 0,
        right: 40_000,
        bottom: 40_000,
    };
    let failing_paint = || unsafe {
        let hdc = GetDC(Some(window.hwnd));
        ui::paint(hdc, impossible, ui::Scale(ui::BASE_DPI), ui::Rgb(0), |_| {});
        ReleaseDC(Some(window.hwnd), hdc);
    };
    for _ in 0..3 {
        unsafe {
            let _ = ValidateRect(Some(window.hwnd), None);
        }
        failing_paint();
        assert!(waiting_to_paint(window.hwnd));
    }
    unsafe {
        let _ = ValidateRect(Some(window.hwnd), None);
    }
    failing_paint();
    assert!(!waiting_to_paint(window.hwnd));
}

const ON_SCREEN: (i32, i32) = (40, 40);
const PICTURE_STEP: usize = 2;
const BUTTON_POINT: isize = 0x0005_0005;

fn show_on_screen(window: &SettingsWindow) {
    unsafe {
        let _ = SetWindowPos(
            window.hwnd,
            Some(HWND_TOPMOST),
            ON_SCREEN.0,
            ON_SCREEN.1,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(window.hwnd, SW_SHOWNOACTIVATE);
    }
    paint_everything(window);
}

fn picture_of(control: HWND) -> Vec<u32> {
    let area = ui::client_rect(control);
    let (width, height) = (area.right, area.bottom);
    let buffer = ui::Buffer::new((width, height)).unwrap();
    unsafe {
        let source = GetDC(Some(control));
        let _ = BitBlt(
            buffer.memory,
            0,
            0,
            width,
            height,
            Some(source),
            0,
            0,
            SRCCOPY,
        );
        ReleaseDC(Some(control), source);
    }
    let mut picture = Vec::new();
    for row in (0..height).step_by(PICTURE_STEP) {
        for column in (0..width).step_by(PICTURE_STEP) {
            picture.push(unsafe { GetPixel(buffer.memory, column, row) }.0);
        }
    }
    picture
}

const NATIVE_DRAWERS: [&str; 14] = [
    "BM_SETCHECK",
    "WM_SETTEXT",
    "WM_ENABLE",
    "WM_SETFOCUS",
    "BM_SETSTATE",
    "WM_LBUTTONDOWN",
    "WM_LBUTTONUP",
    "WM_KILLFOCUS",
    "WM_MOUSEMOVE",
    "WM_MOUSELEAVE",
    "WM_THEMECHANGED",
    "SetWindowPos",
    "WM_KEYDOWN",
    "WM_KEYUP",
];

fn poke(control: HWND, message: &str) {
    let flipped = 1 - send(control, BM_GETCHECK, 0, 0);
    unsafe {
        match message {
            "BM_SETCHECK" => {
                send(control, BM_SETCHECK, flipped as usize, 0);
            }
            "WM_SETTEXT" => {
                let _ = SetWindowTextW(control, w!("another name"));
            }
            "WM_ENABLE" => {
                let _ = EnableWindow(control, false);
            }
            "WM_SETFOCUS" => {
                send(control, WM_SETFOCUS, 0, 0);
            }
            "BM_SETSTATE" => {
                send(control, BM_SETSTATE, 1, 0);
            }
            "WM_LBUTTONDOWN" => {
                send(control, WM_LBUTTONDOWN, MK_LBUTTON.0 as usize, BUTTON_POINT);
            }
            "WM_LBUTTONUP" => {
                send(control, WM_LBUTTONUP, 0, BUTTON_POINT);
            }
            "WM_KEYDOWN" => {
                send(control, WM_KEYDOWN, VK_SPACE.0 as usize, 0);
            }
            "WM_KEYUP" => {
                send(
                    control,
                    WM_KEYUP,
                    VK_SPACE.0 as usize,
                    0xC000_0001u32 as isize,
                );
            }
            "WM_KILLFOCUS" => {
                send(control, WM_KILLFOCUS, 0, 0);
            }
            "WM_MOUSEMOVE" => {
                send(control, WM_MOUSEMOVE, 0, BUTTON_POINT);
            }
            "WM_MOUSELEAVE" => {
                send(control, WM_MOUSELEAVE, 0, 0);
            }
            "WM_THEMECHANGED" => {
                send(control, WM_THEMECHANGED, 0, 0);
            }
            _ => {
                let _ = SetWindowPos(
                    control,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

fn shows_native_colours(picture: &[u32]) -> bool {
    let button_face = unsafe { GetSysColor(COLOR_BTNFACE) };
    picture
        .iter()
        .any(|colour| *colour == WHITE || *colour == button_face)
}

#[test]
fn a_skinned_control_never_paints_itself_in_the_native_style() {
    let _ui = ui::one_window_at_a_time();
    force_dark_theme(Some(true));
    let window = open(&Config::default());
    show_on_screen(&window);
    let mut native = Vec::new();
    for name in ["General", "Suggest as I type"] {
        let control = control(&window, name);
        let rest = picture_of(control);
        assert!(
            rest.iter().any(|pixel| *pixel != rest[0]),
            "the picture of {name} could not be read back"
        );
        assert!(!shows_native_colours(&rest), "{name} at rest");
        for message in NATIVE_DRAWERS {
            poke(control, message);
            if shows_native_colours(&picture_of(control)) {
                native.push(format!("{message} on {name}"));
            }
        }
        unsafe {
            let _ = ReleaseCapture();
        }
    }
    force_dark_theme(None);
    assert!(native.is_empty(), "painted natively: {native:?}");
}

#[test]
fn a_skinned_control_keeps_its_own_check_state_and_asks_for_the_radio_keys() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    let radio = control(&window, "General");
    let toggle = control(&window, "Suggest as I type");
    for control in [radio, toggle] {
        send(control, BM_SETCHECK, 1, 0);
        assert_eq!(send(control, BM_GETCHECK, 0, 0), 1);
        send(control, BM_SETCHECK, 0, 0);
        assert_eq!(send(control, BM_GETCHECK, 0, 0), 0);
    }
    let wants = |control| send(control, WM_GETDLGCODE, 0, 0) as u32 & DLGC_RADIOBUTTON;
    assert_ne!(wants(radio), 0);
    assert_eq!(wants(toggle), 0);
}

fn tab_stop(control: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(control, GWL_STYLE) };
    style as u32 & WS_TABSTOP.0 != 0
}

#[test]
fn only_the_chosen_radio_is_a_tab_stop_and_arrowing_onto_one_chooses_it() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    assert!(checked(&window, "Home"));
    assert!(tab_stop(control(&window, "Home")));
    assert!(!tab_stop(control(&window, "General")));
    unsafe {
        let _ = SetFocus(Some(control(&window, "General")));
    }
    pump(&window);
    assert!(checked(&window, "General"));
    assert!(!checked(&window, "Home"));
    assert!(tab_stop(control(&window, "General")));
    assert!(!tab_stop(control(&window, "Home")));
}

#[test]
fn focus_moved_by_the_window_itself_never_chooses_a_page() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    assert!(checked(&window, "Home"));
    ui::focus_quietly(control(&window, "General"));
    pump(&window);
    assert!(checked(&window, "Home"));
    assert!(!checked(&window, "General"));
}

#[test]
fn a_choice_group_with_nothing_chosen_keeps_its_first_option_reachable_by_tab() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    let home = control(&window, "Home");
    send(home, BM_SETCHECK, 0, 0);
    assert!(tab_stop(home));
    assert!(!tab_stop(control(&window, "General")));
}

const WHITE: u32 = 0x00FF_FFFF;

#[test]
fn scrolling_only_moves_controls_and_sends_them_nothing_that_draws() {
    let _ui = ui::one_window_at_a_time();
    let touches = Touches::default();
    let lines = (0..40)
        .map(|number| {
            memory_line(
                MemoryKind::Wrote,
                &format!("Line {number}"),
                "Notepad",
                "note",
            )
        })
        .collect();
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(lines),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        ..Config::default()
    };
    let window = SettingsWindow::open(&config, ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Memory);
    watch_every_control(&window, &touches);
    let before = read(|model| model.layout.controls.len()).unwrap();
    assert!(before > 0);
    let delta = (-120i16) as u16 as usize;
    for _ in 0..3 {
        send(window.hwnd, WM_MOUSEWHEEL, delta << 16, 0);
    }
    assert!(read(|model| model.scroll).unwrap() > 0);
    assert_eq!(touches.total(), 0);
}

fn announced(control: HWND, property: i32) -> i32 {
    let mut node = HUIANODE::default();
    let mut value = VARIANT::default();
    unsafe {
        UiaNodeFromHandle(control, &mut node).unwrap();
        UiaGetPropertyValue(node, property, &mut value).unwrap();
        let _ = UiaNodeRelease(node);
    }
    i32::try_from(&value).unwrap()
}

fn control_type(control: HWND) -> i32 {
    announced(control, UIA_ControlTypePropertyId.0)
}

#[test]
fn a_skinned_control_is_announced_as_a_radio_button_or_a_check_box_with_its_state() {
    let _ui = ui::one_window_at_a_time();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let window = open(&Config::default());
    let radio = control(&window, "General");
    let toggle = control(&window, "Suggest as I type");
    assert_eq!(control_type(radio), UIA_RadioButtonControlTypeId.0);
    assert_eq!(control_type(toggle), UIA_CheckBoxControlTypeId.0);
    send(toggle, BM_SETCHECK, 1, 0);
    assert_eq!(announced(toggle, UIA_ToggleToggleStatePropertyId.0), 1);
    send(toggle, BM_SETCHECK, 0, 0);
    assert_eq!(announced(toggle, UIA_ToggleToggleStatePropertyId.0), 0);
    send(radio, BM_SETCHECK, 1, 0);
    assert_ne!(announced(radio, UIA_SelectionItemIsSelectedPropertyId.0), 0);
}

#[test]
fn every_check_and_radio_on_every_page_is_announced_with_its_control_type() {
    let _ui = ui::one_window_at_a_time();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let overview = Overview {
        stats: StatsView {
            today: pith_core::Counts {
                shown: 1,
                ..Default::default()
            },
            ..Default::default()
        },
        ..Overview::default()
    };
    let window =
        SettingsWindow::open(&Config::default(), ModelPreset::Standard, &overview).unwrap();
    let mut wrong = Vec::new();
    for page in Page::ALL {
        window.show_page(page);
        let wanted: Vec<(i32, i32)> = read(|model| {
            model
                .layout
                .controls
                .iter()
                .filter_map(|placed| match placed.item.face.class() {
                    layout::Class::Check => Some((placed.id, UIA_CheckBoxControlTypeId.0)),
                    layout::Class::Radio { .. } => {
                        Some((placed.id, UIA_RadioButtonControlTypeId.0))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap();
        for (id, kind) in wanted {
            let control = unsafe { GetDlgItem(Some(window.hwnd), id) }.unwrap();
            if control_type(control) != kind {
                wrong.push(format!("{page:?} {id}"));
            }
        }
    }
    assert!(wrong.is_empty(), "not announced: {wrong:?}");
}

fn models_overview(downloaded: &[ModelPreset], stage: ModelStage) -> Overview {
    Overview {
        models: ModelsView {
            downloaded: downloaded.to_vec(),
            partial: Vec::new(),
            stage,
            local_runtime: None,
            folder: std::path::PathBuf::new(),
        },
        ..Overview::default()
    }
}

fn list_rows(layout: &layout::Layout) -> Vec<&layout::PlacedRow> {
    layout
        .blocks
        .iter()
        .filter_map(|block| match block {
            layout::Block::List(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .collect()
}

fn control_names(layout: &layout::Layout) -> Vec<String> {
    layout
        .controls
        .iter()
        .map(|placed| placed.item.name.clone())
        .collect()
}

fn row_of<'a>(layout: &'a layout::Layout, title: &str) -> &'a layout::PlacedRow {
    list_rows(layout)
        .into_iter()
        .find(|row| row.title.as_ref().is_some_and(|(_, text)| text == title))
        .unwrap_or_else(|| panic!("no row titled {title}"))
}

const CATALOG_DOWNLOADED: [ModelPreset; 2] = [ModelPreset::Granite4, ModelPreset::Standard];

#[test]
fn the_model_page_shows_runtime_choices_and_reports_cpu_fallback() {
    let _ui = ui::one_window_at_a_time();
    let config = Config {
        inference_runtime: InferenceRuntime::Gpu,
        ..Config::default()
    };
    let mut overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    overview.models.local_runtime = Some(InferenceRuntime::Cpu);
    let layout = built(Page::Model, &config, &overview);
    let row = row_of(&layout, "Run the model on");
    assert_eq!(row.status.as_ref().unwrap().1, "Using CPU fallback");
    for runtime in [InferenceRuntime::Cpu, InferenceRuntime::Gpu] {
        assert!(layout.controls.iter().any(|placed| {
            placed.item.action == action::Action::Apply(Setting::InferenceRuntime(runtime))
        }));
    }
}

#[test]
fn cpu_thread_choices_are_disabled_when_gpu_is_selected() {
    let _ui = ui::one_window_at_a_time();
    let overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    for (runtime, enabled) in [
        (InferenceRuntime::Cpu, true),
        (InferenceRuntime::Gpu, false),
    ] {
        let config = Config {
            inference_runtime: runtime,
            ..Config::default()
        };
        let layout = built(Page::Model, &config, &overview);
        let threads: Vec<_> = layout
            .controls
            .iter()
            .filter(|placed| {
                matches!(
                    placed.item.action,
                    action::Action::Apply(Setting::Threads(_))
                )
            })
            .collect();
        assert!(!threads.is_empty());
        assert!(threads.iter().all(|placed| placed.item.enabled == enabled));
    }
}

#[test]
fn a_gpu_thread_click_cannot_apply_a_setting() {
    let _ui = ui::one_window_at_a_time();
    let config = Config {
        inference_runtime: InferenceRuntime::Gpu,
        ..Config::default()
    };
    let window = open(&config);
    window.show_page(Page::Model);
    let id = read(|model| {
        model
            .layout
            .controls
            .iter()
            .find(|placed| placed.item.action == action::Action::Apply(Setting::Threads(1)))
            .map(|placed| placed.id)
    })
    .flatten()
    .unwrap();
    take_events();
    send(window.hwnd(), WM_CLICKED, id as usize, 0);
    assert!(take_events().is_empty());
}

#[test]
fn the_model_page_has_a_row_per_catalog_entry_with_the_buttons_its_state_allows() {
    let _ui = ui::one_window_at_a_time();
    let overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    let layout = built(Page::Model, &Config::default(), &overview);
    let names = control_names(&layout);
    let has = |name: &str| names.iter().any(|known| known == name);
    for preset in ModelPreset::ALL {
        let label = preset.label();
        let row = row_of(&layout, label);
        let caption = &row.caption.as_ref().unwrap().1;
        let entry = preset.entry();
        assert!(caption.contains(entry.maker), "{label}: {caption}");
        assert!(caption.contains(entry.about), "{label}: {caption}");
        assert!(caption.contains("MB download"), "{label}: {caption}");
        assert!(caption.contains("of memory"), "{label}: {caption}");
        let in_use = preset == ModelPreset::Standard;
        let downloaded = CATALOG_DOWNLOADED.contains(&preset);
        assert_eq!(
            row.status.as_ref().map(|(_, text)| text.as_str()),
            in_use.then_some("\u{2713} In use"),
            "{label}"
        );
        assert_eq!(has(&format!("Use: {label} model")), downloaded && !in_use);
        assert_eq!(
            has(&format!("Delete: {label} model")),
            downloaded && !in_use
        );
        assert_eq!(
            has(&format!("Download and use: {label} model")),
            !downloaded
        );
    }
    let recommended = list_rows(&layout)
        .into_iter()
        .filter(|row| {
            row.caption
                .as_ref()
                .is_some_and(|(_, text, _)| text.ends_with("Recommended for this PC."))
        })
        .count();
    assert_eq!(recommended, 1);
}

#[test]
fn the_model_page_shows_a_download_a_load_and_a_failure_inside_the_selected_row() {
    let _ui = ui::one_window_at_a_time();
    let config = Config {
        model: Some(ModelPreset::Qwen35Large),
        ..Config::default()
    };
    let transfer = Transfer::new(100_000_000, 730_894_528);
    let rows = [
        (
            ModelStage::Downloading(transfer),
            "Downloading: 100 of 731 MB",
        ),
        (ModelStage::Loading, "Getting the model ready."),
        (ModelStage::Failed("No internet.".into()), "No internet."),
    ];
    for (stage, caption) in rows {
        let layout = built(Page::Model, &config, &models_overview(&[], stage.clone()));
        let titles: Vec<&str> = list_rows(&layout)
            .iter()
            .filter_map(|row| row.title.as_ref().map(|(_, text)| text.as_str()))
            .collect();
        assert!(
            ModelPreset::ALL
                .iter()
                .all(|preset| titles.contains(&preset.label())),
            "{stage:?}"
        );
        assert!(
            !titles
                .iter()
                .any(|title| title.contains("Downloading") || title.contains("Loading")),
            "{stage:?}"
        );
        let selected = row_of(&layout, ModelPreset::Qwen35Large.label());
        assert!(
            selected.caption.as_ref().unwrap().1.starts_with(caption),
            "{stage:?}"
        );
        let failed = matches!(stage, ModelStage::Failed(_));
        assert_eq!(
            selected.status.as_ref().map(|(_, text)| text.as_str()),
            (!failed).then_some("Selected")
        );
        assert_eq!(
            control_names(&layout).contains(&"Retry".to_string()),
            failed
        );
    }
    let ready = built(
        Page::Model,
        &config,
        &models_overview(&[], ModelStage::Ready),
    );
    let selected = row_of(&ready, ModelPreset::Qwen35Large.label());
    assert_eq!(selected.status.as_ref().unwrap().1, "\u{2713} In use");
    assert!(
        selected
            .caption
            .as_ref()
            .unwrap()
            .1
            .starts_with(ModelPreset::Qwen35Large.entry().maker)
    );
}

#[test]
fn the_picker_gives_way_to_the_external_row_for_a_server_or_a_file() {
    let _ui = ui::one_window_at_a_time();
    let remote = Config {
        remote_url: Some("https://api.example.com/v1".into()),
        model: Some(ModelPreset::Granite4),
        ..Config::default()
    };
    let overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    let layout = built(Page::Model, &remote, &overview);
    let titles: Vec<String> = list_rows(&layout)
        .iter()
        .filter_map(|row| row.title.as_ref().map(|(_, text)| text.clone()))
        .collect();
    for preset in ModelPreset::ALL {
        assert!(!titles.iter().any(|title| title == preset.label()));
    }
    assert!(control_names(&layout).contains(&"Open settings file".to_string()));
    assert!(!control_names(&layout).contains(&"Use the built-in models".to_string()));
}

#[test]
fn the_model_page_shows_the_models_folder_and_offers_an_own_file_while_the_built_in_models_are_used()
 {
    let _ui = ui::one_window_at_a_time();
    let folder = std::path::PathBuf::from(r"D:\Pith models");
    let mut overview = models_overview(&[], ModelStage::Ready);
    overview.models.folder = folder.clone();
    let layout = built(Page::Model, &Config::default(), &overview);
    let row = row_of(&layout, "Models folder");
    assert_eq!(
        row.caption.as_ref().unwrap().1,
        folder.display().to_string()
    );
    assert!(row_of(&layout, "Use your own model file").caption.is_some());
    let names = control_names(&layout);
    for name in [
        "Change models folder",
        "Open models folder",
        "Choose a model file",
    ] {
        assert!(names.contains(&name.to_string()), "{name}: {names:?}");
    }
}

#[test]
fn an_own_model_file_shows_its_name_and_can_be_swapped_for_the_built_in_models() {
    let _ui = ui::one_window_at_a_time();
    let config = Config {
        model_path: Some(std::path::PathBuf::from(r"D:\models\own-model.gguf")),
        models_dir: Some(std::path::PathBuf::from("kept")),
        ..Config::default()
    };
    let layout = built(
        Page::Model,
        &config,
        &models_overview(&[], ModelStage::Ready),
    );
    let row = row_of(&layout, "Using your own model file");
    assert_eq!(row.caption.as_ref().unwrap().1, "own-model.gguf");
    let names = control_names(&layout);
    assert!(names.contains(&"Use the built-in models".to_string()));
    assert!(names.contains(&"Choose a model file".to_string()));
    assert!(!names.contains(&"Change models folder".to_string()));
    let failed = models_overview(&[], ModelStage::Failed("not a GGUF file".into()));
    let layout = built(Page::Model, &config, &failed);
    let row = row_of(&layout, "Using your own model file");
    assert_eq!(row.caption.as_ref().unwrap().1, "not a GGUF file");
    assert!(control_names(&layout).contains(&"Use the built-in models".to_string()));
}

#[test]
fn use_delete_and_download_send_the_events_the_app_acts_on() {
    let _ui = ui::one_window_at_a_time();
    let overview = models_overview(&CATALOG_DOWNLOADED, ModelStage::Ready);
    let window =
        SettingsWindow::open(&Config::default(), ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Model);
    take_events();
    click(&window, "Delete: Granite 4.0 350M model");
    assert_eq!(take_events(), [UiEvent::DeleteModel(ModelPreset::Granite4)]);
    click(&window, "Use: Granite 4.0 350M model");
    assert_eq!(
        take_events(),
        [UiEvent::Apply(Setting::Model(ModelPreset::Granite4))]
    );
    assert!(!has_control("Use: Granite 4.0 350M model"));
    click(&window, "Download and use: Qwen3 1.7B model");
    assert_eq!(
        take_events(),
        [UiEvent::Apply(Setting::Model(ModelPreset::Large))]
    );
}

fn downloading(done: u64) -> Overview {
    let transfer = Transfer::new(done, 397_000_000);
    models_overview(&[], ModelStage::Downloading(transfer))
}

#[test]
fn a_progress_tick_or_a_new_stage_changes_only_the_selected_row_and_a_new_button_the_page() {
    let _ui = ui::one_window_at_a_time();
    let config = Config::default();
    let at = |overview: &Overview| built(Page::Model, &config, overview);
    let first = at(&downloading(10_000_000));
    let rows = list_rows(&first);
    let selected = rows
        .iter()
        .position(|row| row.status.is_some())
        .expect("a selected row");
    let (top, bottom) = (rows[selected].divider.top, rows[selected + 1].divider.top);
    let within_row = |area: Option<RECT>| {
        let area = area.expect("a row sized area");
        assert!(area.top >= top - 4 && area.bottom <= bottom + 4, "{area:?}");
    };
    let second = at(&downloading(20_000_000));
    assert_ne!(first, second);
    assert_eq!(first.controls, second.controls);
    within_row(first.repaint_area(&second));
    let ready = at(&models_overview(&[], ModelStage::Ready));
    within_row(first.repaint_area(&ready));
    within_row(ready.repaint_area(&first));
    let loading = at(&models_overview(&[], ModelStage::Loading));
    within_row(first.repaint_area(&loading));
    let failed = at(&models_overview(&[], ModelStage::Failed("x".into())));
    within_row(first.repaint_area(&failed));
    let deleted = at(&models_overview(
        &[ModelPreset::Granite4],
        ModelStage::Ready,
    ));
    let kept = at(&models_overview(&[], ModelStage::Ready));
    let small = row_of(&kept, ModelPreset::Granite4.label());
    let area = deleted.repaint_area(&kept).expect("the Small row");
    assert!(area.top >= small.divider.top - 4, "{area:?}");
    assert!(area.bottom <= small.divider.top + 100, "{area:?}");
    assert_eq!(first.repaint_area(&first), None);
}

#[test]
fn a_progress_tick_on_the_open_window_touches_no_control_and_asks_for_one_row_only() {
    let _ui = ui::one_window_at_a_time();
    let touches = Touches::default();
    let config = Config::default();
    let window =
        SettingsWindow::open(&config, ModelPreset::Standard, &downloading(10_000_000)).unwrap();
    window.show_page(Page::Model);
    show_parked(&window);
    watch_every_control(&window, &touches);
    window.refresh(&config, &downloading(20_000_000));
    assert_eq!(touches.total(), 0);
    let mut wanted = RECT::default();
    assert!(unsafe { GetUpdateRect(window.hwnd, Some(&mut wanted), false) }.as_bool());
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(window.hwnd, &mut client);
    }
    assert!(
        wanted.bottom - wanted.top < (client.bottom - client.top) / 4,
        "{wanted:?}"
    );
    assert!(
        wanted.right - wanted.left < client.right - client.left,
        "{wanted:?}"
    );
}

fn scrolling_model(dpi: u32) -> Model {
    let scale = ui::Scale(dpi);
    let viewport = (scale.px(880), scale.px(600));
    let mut model = Model::new(
        (&Config::default(), ModelPreset::Standard),
        &Overview::default(),
        (Theme::detect(), scale),
        viewport,
    );
    model.room = scale.px(900);
    model
}

fn thumb_centre(model: &Model) -> windows::Win32::Foundation::POINT {
    let thumb = model.bar().unwrap().thumb(model.scroll);
    windows::Win32::Foundation::POINT {
        x: thumb.left + 1,
        y: (thumb.top + thumb.bottom) / 2,
    }
}

fn moved_by(at: windows::Win32::Foundation::POINT, dy: i32) -> windows::Win32::Foundation::POINT {
    windows::Win32::Foundation::POINT {
        x: at.x,
        y: at.y + dy,
    }
}

#[test]
fn dragging_the_thumb_follows_the_pointer_and_stays_inside_the_content() {
    for dpi in [96, 144, 192] {
        let mut model = scrolling_model(dpi);
        let start = thumb_centre(&model);
        assert_eq!(model.pressed(start), Effect::Grabbed);
        assert!(model.grip.is_held());
        let mut last = model.scroll;
        for step in 1..=10 {
            let travel = model.scale.px(20) * step;
            assert_eq!(
                model.pointer_moved(moved_by(start, travel)),
                Effect::Scrolled,
                "{dpi} dpi, step {step}"
            );
            assert!(model.scroll > last, "{dpi} dpi, step {step}");
            last = model.scroll;
        }
        model.pointer_moved(moved_by(start, 100_000));
        assert_eq!(model.scroll, model.room, "{dpi} dpi: bottom edge");
        model.pointer_moved(moved_by(start, -100_000));
        assert_eq!(model.scroll, 0, "{dpi} dpi: top edge");
        assert_eq!(model.pointer_moved(moved_by(start, -100_000)), Effect::Idle);
        assert!(model.released(Some(start)));
        assert!(!model.grip.is_held());
    }
}

#[test]
fn the_thumb_stays_under_the_pointer_where_it_was_grabbed() {
    let mut model = scrolling_model(96);
    model.scroll = model.room / 3;
    let thumb = model.bar().unwrap().thumb(model.scroll);
    let grab = windows::Win32::Foundation::POINT {
        x: thumb.left + 1,
        y: thumb.top + 10,
    };
    let before = model.scroll;
    model.pressed(grab);
    model.pointer_moved(grab);
    assert_eq!(model.scroll, before);
    model.pointer_moved(moved_by(grab, 60));
    let after = model.bar().unwrap().thumb(model.scroll);
    assert!((after.top + 10 - (grab.y + 60)).abs() <= 2, "{after:?}");
}

#[test]
fn the_thumb_goes_rest_hot_rest_and_a_held_thumb_ignores_leaving() {
    let mut model = scrolling_model(96);
    let on = thumb_centre(&model);
    let off = windows::Win32::Foundation::POINT { x: 100, y: on.y };
    assert_eq!(model.grip, Grip::Rest);
    assert_eq!(model.pointer_moved(on), Effect::Restyled);
    assert_eq!(model.grip, Grip::Hot);
    assert_eq!(model.pointer_moved(on), Effect::Idle);
    assert_eq!(model.pointer_moved(off), Effect::Restyled);
    assert_eq!(model.grip, Grip::Rest);
    assert_eq!(model.pointer_moved(off), Effect::Idle);
    model.pointer_moved(on);
    assert_eq!(model.pointer_left(), Effect::Restyled);
    assert_eq!(model.grip, Grip::Rest);
    model.pressed(on);
    assert_eq!(model.pointer_left(), Effect::Idle);
    assert!(model.grip.is_held());
    assert!(model.released(None));
    assert_eq!(model.grip, Grip::Rest);
    assert!(!model.released(None));
}

#[test]
fn letting_go_over_the_thumb_leaves_it_hot() {
    let mut model = scrolling_model(96);
    let on = thumb_centre(&model);
    model.pressed(on);
    assert!(model.released(Some(on)));
    assert_eq!(model.grip, Grip::Hot);
}

#[test]
fn clicking_the_track_pages_up_and_down_and_stops_at_the_ends() {
    let mut model = scrolling_model(96);
    let bar = model.bar().unwrap();
    let x = bar.thumb(0).left + 1;
    let below = windows::Win32::Foundation::POINT {
        x,
        y: model.viewport.1 - 1,
    };
    let above = windows::Win32::Foundation::POINT { x, y: 0 };
    assert_eq!(model.pressed(above), Effect::Idle);
    assert_eq!(model.scroll, 0);
    assert_eq!(model.pressed(below), Effect::Scrolled);
    assert_eq!(model.scroll, bar.page());
    assert!(!model.grip.is_held());
    for _ in 0..10 {
        model.pressed(below);
    }
    assert_eq!(model.scroll, model.room);
    assert_eq!(model.pressed(below), Effect::Idle);
    assert_eq!(model.pressed(above), Effect::Scrolled);
    assert_eq!(model.scroll, model.room - bar.page());
}

#[test]
fn a_page_that_fits_has_no_thumb_to_hover_press_or_drag() {
    let mut model = scrolling_model(96);
    model.room = 0;
    let at = windows::Win32::Foundation::POINT {
        x: model.viewport.0 - 6,
        y: 30,
    };
    assert!(model.bar().is_none());
    assert_eq!(model.pointer_moved(at), Effect::Idle);
    assert_eq!(model.pressed(at), Effect::Idle);
    assert_eq!(model.grip, Grip::Rest);
}

#[test]
fn a_page_that_stops_scrolling_mid_drag_lets_go_of_the_thumb() {
    let mut model = scrolling_model(96);
    let on = thumb_centre(&model);
    model.pressed(on);
    model.room = 0;
    assert_eq!(model.pointer_moved(on), Effect::Restyled);
    assert_eq!(model.grip, Grip::Rest);
}

#[test]
fn a_dpi_change_rescales_the_hit_area_and_the_offsets() {
    let mut model = scrolling_model(96);
    let before = model.bar().unwrap();
    model.scale = ui::Scale(192);
    model.viewport = (model.scale.px(880), model.scale.px(600));
    model.room = model.scale.px(900);
    let after = model.bar().unwrap();
    assert_eq!(after.page(), before.page() * 2);
    let old_thumb_spot = thumb_centre(&scrolling_model(96));
    assert_eq!(model.pressed(old_thumb_spot), Effect::Idle);
    let new_spot = thumb_centre(&model);
    assert_eq!(model.pressed(new_spot), Effect::Grabbed);
    model.pointer_moved(moved_by(new_spot, model.viewport.1 / 2));
    assert!(model.scroll > 0 && model.scroll < model.room);
}

#[test]
fn dragging_the_scrollbar_of_a_real_window_scrolls_and_lets_go_on_release_or_lost_capture() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::Model);
    assert!(read(|model| model.room).unwrap() > 0);
    take_events();
    let at = |point: windows::Win32::Foundation::POINT| {
        ((point.y as isize) << 16) | (point.x as isize & 0xFFFF)
    };
    let start = read(thumb_centre).unwrap();
    send(
        window.hwnd,
        WM_LBUTTONDOWN,
        MK_LBUTTON.0 as usize,
        at(start),
    );
    assert_eq!(unsafe { GetCapture() }, window.hwnd);
    assert!(read(|model| model.grip.is_held()).unwrap());
    let mut offsets = Vec::new();
    for step in 1..=5 {
        let point = moved_by(start, step * 40);
        send(window.hwnd, WM_MOUSEMOVE, MK_LBUTTON.0 as usize, at(point));
        offsets.push(read(|model| model.scroll).unwrap());
    }
    assert!(
        offsets.windows(2).all(|pair| pair[0] < pair[1]),
        "{offsets:?}"
    );
    let moved_controls = read(|model| model.layout.controls.len()).unwrap();
    assert!(moved_controls > 0);
    send(window.hwnd, WM_LBUTTONUP, 0, at(moved_by(start, 200)));
    assert_ne!(unsafe { GetCapture() }, window.hwnd);
    assert!(!read(|model| model.grip.is_held()).unwrap());
    let held_at = read(thumb_centre).unwrap();
    send(
        window.hwnd,
        WM_LBUTTONDOWN,
        MK_LBUTTON.0 as usize,
        at(held_at),
    );
    assert!(read(|model| model.grip.is_held()).unwrap());
    send(window.hwnd, WM_CAPTURECHANGED, 0, 0);
    assert!(!read(|model| model.grip.is_held()).unwrap());
    assert_ne!(unsafe { GetCapture() }, window.hwnd);
    assert_eq!(take_events(), []);
}

#[test]
fn leaving_the_model_page_or_closing_settings_does_not_touch_a_running_download() {
    let _ui = ui::one_window_at_a_time();
    let window = SettingsWindow::open(
        &Config::default(),
        ModelPreset::Standard,
        &downloading(10_000_000),
    )
    .unwrap();
    window.show_page(Page::Model);
    take_events();
    for page in [
        Page::Home,
        Page::General,
        Page::Model,
        Page::Memory,
        Page::Model,
    ] {
        window.show_page(page);
    }
    assert_eq!(take_events(), []);
    send(window.hwnd, WM_CLOSE, 0, 0);
    assert_eq!(take_events(), [UiEvent::Closed]);
}

#[test]
fn pressing_the_thumb_and_not_moving_changes_nothing_at_any_offset_and_dpi() {
    for dpi in [96, 144, 192] {
        let model = scrolling_model(dpi);
        let edges = [0, 1, 2, model.room - 2, model.room - 1, model.room];
        for scroll in (0..=model.room).step_by(17).chain(edges) {
            let mut model = scrolling_model(dpi);
            model.scroll = scroll;
            let thumb = model.bar().unwrap().thumb(scroll);
            for offset in [
                0,
                1,
                (thumb.bottom - thumb.top) / 2,
                thumb.bottom - thumb.top - 1,
            ] {
                let grab = windows::Win32::Foundation::POINT {
                    x: thumb.left + 1,
                    y: thumb.top + offset,
                };
                model.scroll = scroll;
                assert_eq!(model.pressed(grab), Effect::Grabbed, "{dpi} dpi, {scroll}");
                assert_eq!(
                    model.pointer_moved(grab),
                    Effect::Idle,
                    "{dpi} dpi, {scroll}"
                );
                assert_eq!(model.scroll, scroll, "{dpi} dpi, {scroll}, grab {offset}");
                model.released(None);
            }
        }
    }
}

#[test]
fn a_wheel_scroll_moves_the_thumb_from_under_a_still_pointer_and_hover_is_checked_again() {
    let mut model = scrolling_model(96);
    let on = thumb_centre(&model);
    assert_eq!(model.pointer_moved(on), Effect::Restyled);
    assert_eq!(model.grip, Grip::Hot);
    assert_eq!(model.hover_at(on), Effect::Idle);
    model.scroll_by(model.room / 2);
    assert_eq!(model.hover_at(on), Effect::Restyled);
    assert_eq!(model.grip, Grip::Rest);
    let moved_under = thumb_centre(&model);
    assert_eq!(model.hover_at(moved_under), Effect::Restyled);
    assert_eq!(model.grip, Grip::Hot);
    model.scroll_by(-model.room);
    assert_eq!(model.hover_at(moved_under), Effect::Restyled);
    assert_eq!(model.grip, Grip::Rest);
}

#[test]
fn checking_hover_again_never_lets_go_of_a_held_thumb() {
    let mut model = scrolling_model(96);
    let on = thumb_centre(&model);
    model.pressed(on);
    model.scroll_by(40);
    let elsewhere = windows::Win32::Foundation::POINT { x: 5, y: 5 };
    assert_eq!(model.hover_at(elsewhere), Effect::Idle);
    assert!(model.grip.is_held());
}

fn with_partial(mut overview: Overview, partial: &[ModelPreset]) -> Overview {
    overview.models.partial = partial.to_vec();
    overview
}

#[test]
fn a_model_that_was_only_partly_downloaded_can_be_resumed_or_deleted() {
    let _ui = ui::one_window_at_a_time();
    let partial = [
        ModelPreset::Large,
        ModelPreset::Qwen35Large,
        ModelPreset::Standard,
    ];
    let overview = with_partial(
        models_overview(&[ModelPreset::Qwen35Large], ModelStage::Ready),
        &partial,
    );
    let layout = built(Page::Model, &Config::default(), &overview);
    let names = control_names(&layout);
    let has = |name: &str| names.iter().any(|known| known == name);
    let caption = |preset: ModelPreset| row_of(&layout, preset.label()).caption.clone().unwrap().1;
    assert!(has("Download and use: Qwen3 1.7B model"));
    assert!(has("Delete: Qwen3 1.7B model"));
    assert!(caption(ModelPreset::Large).contains("Part of it is already downloaded."));
    assert!(has("Use: Qwen3.5 2B model"));
    assert!(has("Delete: Qwen3.5 2B model"));
    assert!(!has("Download and use: Qwen3.5 2B model"));
    assert!(!caption(ModelPreset::Qwen35Large).contains("Part of it"));
    assert!(!has("Delete: Qwen3 0.6B model"));
    assert!(!has("Use: Qwen3 0.6B model"));
    assert!(!has("Download and use: Qwen3 0.6B model"));
    assert!(!caption(ModelPreset::Standard).contains("Part of it"));
    assert!(has("Download and use: Granite 4.0 350M model"));
    assert!(!has("Delete: Granite 4.0 350M model"));
    assert!(!caption(ModelPreset::Granite4).contains("Part of it"));
}

#[test]
fn the_model_being_downloaded_has_no_delete_even_though_its_part_is_on_disk() {
    let _ui = ui::one_window_at_a_time();
    let transfer = Transfer::new(10_000_000, 397_000_000);
    let overview = with_partial(
        models_overview(&[], ModelStage::Downloading(transfer)),
        &[ModelPreset::Standard],
    );
    let layout = built(Page::Model, &Config::default(), &overview);
    let names = control_names(&layout);
    assert!(!names.iter().any(|name| name.contains("Qwen3 0.6B model")));
}

#[test]
fn deleting_a_partly_downloaded_model_sends_the_event_the_app_acts_on() {
    let _ui = ui::one_window_at_a_time();
    let overview = with_partial(
        models_overview(&[], ModelStage::Ready),
        &[ModelPreset::Large],
    );
    let window =
        SettingsWindow::open(&Config::default(), ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Model);
    take_events();
    click(&window, "Delete: Qwen3 1.7B model");
    assert_eq!(take_events(), [UiEvent::DeleteModel(ModelPreset::Large)]);
}

#[test]
fn a_wheel_scroll_over_a_real_window_drops_a_stale_hot_thumb() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::Model);
    let on = read(thumb_centre).unwrap();
    let at = |point: windows::Win32::Foundation::POINT| {
        ((point.y as isize) << 16) | (point.x as isize & 0xFFFF)
    };
    send(window.hwnd, WM_MOUSEMOVE, 0, at(on));
    assert_eq!(read(|model| model.grip), Some(Grip::Hot));
    send(
        window.hwnd,
        WM_MOUSEWHEEL,
        (-120i32 as u16 as usize) << 16,
        0,
    );
    assert_ne!(read(|model| model.scroll), Some(0));
    assert_eq!(read(|model| model.grip), Some(Grip::Rest));
}

fn state_grid() -> Vec<(&'static str, Config, Overview)> {
    let chosen = |preset: ModelPreset| Config {
        model: Some(preset),
        ..Config::default()
    };
    let transfer = Transfer::new(120_000_000, 397_000_000);
    let on_disk = [ModelPreset::Granite4, ModelPreset::Qwen35Large];
    let partial = |mut overview: Overview, parts: &[ModelPreset]| {
        overview.models.partial = parts.to_vec();
        overview
    };
    vec![
        (
            "ready",
            Config::default(),
            models_overview(&on_disk, ModelStage::Ready),
        ),
        (
            "nothing downloaded",
            Config::default(),
            models_overview(&[], ModelStage::Ready),
        ),
        (
            "loading",
            Config::default(),
            models_overview(&on_disk, ModelStage::Loading),
        ),
        (
            "downloading",
            chosen(ModelPreset::Large),
            models_overview(&on_disk, ModelStage::Downloading(transfer)),
        ),
        (
            "failed",
            chosen(ModelPreset::Large),
            models_overview(&on_disk, ModelStage::Failed("Offline.".into())),
        ),
        (
            "use another",
            chosen(ModelPreset::Granite4),
            models_overview(&on_disk, ModelStage::Ready),
        ),
        (
            "loading another",
            chosen(ModelPreset::Qwen35Large),
            models_overview(&on_disk, ModelStage::Loading),
        ),
        (
            "parts",
            Config::default(),
            partial(
                models_overview(&on_disk, ModelStage::Ready),
                &[ModelPreset::Large, ModelPreset::Granite4],
            ),
        ),
        (
            "recommended row downloading",
            chosen(ModelPreset::Standard),
            partial(
                models_overview(&[], ModelStage::Downloading(transfer)),
                &[ModelPreset::Large],
            ),
        ),
    ]
}

fn row_tops(layout: &layout::Layout) -> Vec<i32> {
    list_rows(layout)
        .iter()
        .map(|row| row.divider.top)
        .collect()
}

#[test]
fn a_model_action_never_moves_a_row_or_renumbers_the_controls_after_it() {
    let _ui = ui::one_window_at_a_time();
    for scale in [96, 144, 192] {
        let mut layouts = Vec::new();
        for (name, config, overview) in state_grid() {
            let mut model = Model::new(
                (&config, ModelPreset::Standard),
                &overview,
                (Theme::detect(), ui::Scale(scale)),
                layout::DEFAULT_CLIENT,
            );
            model.page = Page::Model;
            layouts.push((name, layout::build(&model)));
        }
        let (first_name, first) = &layouts[0];
        for (name, layout) in &layouts[1..] {
            assert_eq!(
                row_tops(layout),
                row_tops(first),
                "{name} against {first_name} at {scale} dpi"
            );
            assert_eq!(
                layout.content_height, first.content_height,
                "{name} against {first_name} at {scale} dpi"
            );
            for later in ["1 min", "Never", "Pause on battery saver", "Auto", "4"] {
                assert_eq!(
                    id_in(layout, later),
                    id_in(first, later),
                    "{later} in {name} at {scale} dpi"
                );
            }
        }
    }
}

fn id_in(layout: &layout::Layout, name: &str) -> Option<i32> {
    layout
        .controls
        .iter()
        .find(|placed| placed.item.name == name)
        .map(|placed| placed.id)
}

#[test]
fn the_page_changing_height_under_a_held_thumb_keeps_the_offset_until_the_pointer_moves() {
    let mut model = scrolling_model(96);
    let start = thumb_centre(&model);
    model.pressed(start);
    let at = moved_by(start, 120);
    model.pointer_moved(at);
    let offset = model.scroll;
    assert!(offset > 0);
    for change in [40, 400, -200, -300] {
        model.room += change;
        assert_eq!(model.pointer_moved(at), Effect::Idle, "{change}");
        assert_eq!(model.scroll, offset, "{change}");
    }
    model.pointer_moved(moved_by(at, 30));
    let below = model.scroll;
    assert!(below > offset);
    model.pointer_moved(moved_by(at, -30));
    assert!(model.scroll < offset);
}

#[test]
fn a_button_that_goes_away_hands_focus_to_its_neighbour_without_moving_the_page() {
    let _ui = ui::one_window_at_a_time();
    let downloaded = [ModelPreset::Granite4, ModelPreset::Standard];
    let overview = models_overview(&downloaded, ModelStage::Ready);
    let config = Config::default();
    let window = SettingsWindow::open(&config, ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Model);
    show_parked(&window);
    unsafe {
        let _ = SetWindowPos(
            window.hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    let last = "Download and use: Qwen3 1.7B model";
    unsafe {
        let _ = SetFocus(Some(control(&window, last)));
    }
    paint_everything(&window);
    let scrolled = read(|model| model.scroll).unwrap();
    assert!(scrolled > 0);
    let chosen = Config {
        model: Some(ModelPreset::Large),
        ..Config::default()
    };
    window.refresh(
        &chosen,
        &models_overview(&downloaded, ModelStage::Downloading(Transfer::new(1, 2))),
    );
    paint_everything(&window);
    assert!(!has_control(last));
    assert_eq!(read(|model| model.scroll), Some(scrolled));
    let focused = unsafe { GetFocus() };
    assert!(!focused.is_invalid());
    let id = unsafe { GetDlgCtrlID(focused) };
    assert!(id >= layout::PAGE_ID, "focus went to {id}");
}

fn pending_paint(window: &SettingsWindow) -> RECT {
    let mut area = RECT::default();
    unsafe {
        let _ = GetUpdateRect(window.hwnd, Some(&mut area), false);
    }
    area
}

fn general_page_on_screen() -> SettingsWindow {
    let window = open(&Config::default());
    window.show_page(Page::General);
    show_parked(&window);
    window
}

#[test]
fn a_click_that_scrolls_a_switch_into_view_still_repaints_the_whole_page() {
    let _ui = ui::one_window_at_a_time();
    let window = general_page_on_screen();
    by_message(control(&window, "Start with Windows"));
    pump(&window);
    assert!(read(|model| model.scroll).unwrap() > 0);
    assert!(checked(&window, "Start with Windows"));
    assert_eq!(pending_paint(&window), ui::client_rect(window.hwnd));
}

#[test]
fn a_second_scroll_before_a_paint_keeps_the_whole_page_waiting() {
    let _ui = ui::one_window_at_a_time();
    let window = general_page_on_screen();
    let delta = (-120i16) as u16 as usize;
    send(window.hwnd, WM_MOUSEWHEEL, delta << 16, 0);
    click(&window, "Fix typos");
    assert!(read(|model| model.scroll).unwrap() > 0);
    assert_eq!(pending_paint(&window), ui::client_rect(window.hwnd));
}
