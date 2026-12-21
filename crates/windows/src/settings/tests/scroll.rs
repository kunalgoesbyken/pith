use super::*;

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
