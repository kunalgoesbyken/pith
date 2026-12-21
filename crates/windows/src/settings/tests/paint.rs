use super::*;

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
    crate::settings::window::relayout(window.hwnd);
    crate::settings::window::relayout(window.hwnd);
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
    crate::settings::window::relayout(window.hwnd);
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
