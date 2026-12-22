use super::*;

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
    click(&window, "How often: Fewer");
    click(&window, "Suggestion length: Short");
    click(&window, "When to suggest: Only when I ask");
    click(&window, "Tab keeps: Everything");
    assert_eq!(
        take_events(),
        [
            UiEvent::Apply(Setting::Suggestions(Suggestions::Fewer)),
            UiEvent::Apply(Setting::Length(Length::Short)),
            UiEvent::Apply(Setting::TriggerMode(pith_core::TriggerMode::Manual)),
            UiEvent::Apply(Setting::TabAccepts(pith_core::TabAccepts::All)),
        ]
    );
    assert!(!checked(&window, "Tab keeps: A phrase"));
    assert!(checked(&window, "Tab keeps: Everything"));
    assert!(checked(&window, "How often: Fewer"));
    assert!(checked(&window, "Suggestion length: Short"));
    assert!(checked(&window, "When to suggest: Only when I ask"));
    assert!(!checked(&window, "When to suggest: As I type"));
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
