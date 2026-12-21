use super::*;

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
