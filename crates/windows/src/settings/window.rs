use pith_core::{KeyAction, Setting, Tidied};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EndPaint, ExcludeClipRect, HDC, InvalidateRect, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_INVALIDATE,
    RDW_UPDATENOW, RedrawWindow,
};
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::action::Action;
use super::controls::{
    draw_controls, handing_focus_over, plan, print_fields, reconcile, typing_in,
};
use super::layout::{self, DEFAULT_CLIENT, FIELD_ID, Field, MIN_CLIENT, NAV_ID, PAGE_ID};
use super::model::{self, Model, read, update};
use super::page::Page;
use super::pages::refused_note;
use super::recorder::{Recorded, interpret};
use super::slider::{self, TBM_GETPOS};
use super::view::{draw_item, paint_page};
use super::{Overview, UiEvent, emit, picker, scrollbar};
use crate::host::appearance::is_animation_change;
use crate::host::wide::wide;
use crate::settings::messages::{WM_CLICKED, WM_RECORDED, WM_RELAYOUT};
use crate::ui::field;
use crate::ui::{self, BASE_DPI, Scale, Theme, height, rect, width};

pub const WINDOW: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0 | WS_CLIPSIBLINGS.0);
const CLASS: PCWSTR = w!("PithHome");
const TITLE: PCWSTR = w!("Pith");
const REVEAL_MARGIN: i32 = 16;
const TEXT_BLEED: i32 = 2;
const CALENDAR_FILE_LABEL: &str = "Calendar files";
const CALENDAR_FILE_PATTERN: &str = "*.ics";
const MEMORY_EXPORT_TITLE: &str = "Export Pith memory (plain text, not encrypted)";
const MEMORY_EXPORT_LABEL: &str = "JSON files";
const MEMORY_EXPORT_PATTERN: &str = "*.json";
const MEMORY_EXPORT_NAME: &str = "pith-memory.json";
const MEMORY_EXPORT_EXTENSION: &str = "json";
const UNUSABLE_KEY: &str = "That key can not be used for a shortcut.";

fn frame_for(scale: Scale, logical: (i32, i32)) -> (i32, i32) {
    let content = rect(0, 0, scale.px(logical.0), scale.px(logical.1));
    ui::frame_size(content, WINDOW, scale.0)
}

fn redraw(window: HWND) {
    unsafe {
        let _ = RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

fn paint_now(window: HWND) {
    unsafe {
        let _ = RedrawWindow(Some(window), None, None, RDW_UPDATENOW | RDW_ALLCHILDREN);
    }
}

fn repaint_page(window: HWND) {
    unsafe {
        let _ = RedrawWindow(Some(window), None, None, RDW_INVALIDATE);
    }
}

pub(super) fn repaint_area(window: HWND, area: RECT) {
    let wider = RECT {
        left: area.left - TEXT_BLEED,
        top: area.top - TEXT_BLEED,
        right: area.right + TEXT_BLEED,
        bottom: area.bottom + TEXT_BLEED,
    };
    unsafe {
        let _ = InvalidateRect(Some(window), Some(&wider), false);
    }
}

pub fn relayout(window: HWND) {
    let Some(mut built) = read(layout::build) else {
        return;
    };
    if update(|model| model.fit(built.content_height)) == Some(true) {
        built = read(layout::build).unwrap_or(built);
    }
    let Some((changed, area, thumb_moved)) = update(|model| {
        let before = std::mem::replace(&mut model.layout, built);
        (
            before != model.layout,
            before.repaint_area(&model.layout),
            before.thumb != model.layout.thumb,
        )
    }) else {
        return;
    };
    reconcile(
        window,
        ui::instance().unwrap_or_default(),
        &plan(),
        |rebuilt| {
            match (changed, area) {
                (false, _) => {}
                (true, Some(area)) => repaint_area(window, area),
                (true, None) => repaint_page(window),
            }
            if rebuilt {
                paint_now(window);
            }
        },
    );
    if thumb_moved {
        scrollbar::rehover(window);
    }
}

fn refresh_icons(window: HWND) {
    if let Some((theme, dpi)) = read(|model| (model.theme, model.scale.0)) {
        ui::set_window_icons(window, &theme, dpi);
    }
}

fn activated(window: HWND, wparam: WPARAM) {
    if let Some(theme) = read(|model| model.theme) {
        ui::set_caption_for(window, &theme, wparam);
    }
}

fn refresh_motion() {
    if let Some(theme) = read(|model| model.theme) {
        ui::motion::follow(&theme);
    }
}

fn retheme(window: HWND) {
    let theme = Theme::detect();
    ui::apply_chrome(window, &theme);
    update(|model| model.theme = theme);
    ui::motion::reset();
    refresh_motion();
    refresh_icons(window);
    relayout(window);
    restyle_fields(window);
    redraw(window);
}

fn paint_client(window: HWND, hdc: HDC) {
    paint_with(
        window,
        hdc,
        ui::client_rect(window),
        (|_: &ui::Canvas| {}, |_| {}),
    );
}

fn paint_with(
    window: HWND,
    hdc: HDC,
    damage: RECT,
    (inline, then): (impl FnOnce(&ui::Canvas), impl FnOnce(HDC)),
) {
    read(|model| {
        ui::paint_then(
            hdc,
            (ui::client_rect(window), damage),
            model.scale,
            model.theme.palette.page,
            (
                |canvas: &ui::Canvas| {
                    paint_page(canvas, model);
                    inline(canvas);
                },
                then,
            ),
        );
    });
}

fn dispatch(window: HWND, event: UiEvent) {
    update(|model| model.absorb(&event));
    emit(event);
    relayout(window);
}

fn go(window: HWND, page: Page) {
    update(|model| model.go(page));
    relayout(window);
}

fn apply(window: HWND, setting: Setting) {
    let Some(config) = read(|model| model.config.clone()) else {
        return;
    };
    match setting.checked(&config) {
        Ok(setting) => {
            update(|model| {
                model.recording = None;
                model.notice = None;
            });
            dispatch(window, UiEvent::Apply(setting));
        }
        Err(message) => {
            update(|model| {
                model.recording = None;
                model.notice = Some(message);
            });
            relayout(window);
        }
    }
}

fn begin_recording(window: HWND, binding: KeyAction, slot: usize) {
    update(|model| {
        model.recording = Some((binding, slot));
        model.notice = None;
    });
    relayout(window);
}

fn click(window: HWND, id: i32) {
    let Some(action) = read(|model| {
        model
            .layout
            .control(id)
            .filter(|placed| placed.item.enabled)
            .map(|placed| placed.item.action.clone())
    })
    .flatten() else {
        return;
    };
    match action {
        Action::None => {}
        Action::Go(page) => go(window, page),
        Action::ListPage(page) => {
            update(|model| model.list_page = page);
            relayout(window);
        }
        Action::Apply(setting) => apply(window, setting),
        Action::Emit(event) => dispatch(window, event),
        Action::Record(binding, slot) => begin_recording(window, binding, slot),
        Action::SaveAbout => save_about(window),
        Action::SaveCalendar => save_calendar(window),
        Action::SaveHidden => save_hidden(window),
        Action::ChooseCalendarFile => choose_calendar_file(window),
        Action::ForgetLine(index) => forget_line(window, index),
        Action::ReviewImport => review_import(window),
        Action::SkipImport(index) => skip_import(window, index),
        Action::CancelImport => finish_import(window, false),
        Action::AddImport => finish_import(window, true),
        Action::ChooseApp => {
            let config = read(|model| model.config.clone());
            if let Some(setting) = config.and_then(|config| picker::choose_app(window, id, &config))
            {
                apply(window, setting);
            }
        }
        Action::ChooseHiddenApp => {
            let config = read(|model| model.config.clone());
            if let Some(setting) =
                config.and_then(|config| picker::choose_hidden_app(window, id, &config))
            {
                apply(window, setting);
            }
        }
        Action::ChooseModelsFolder => {
            let start = read(|model| model.overview.models.folder.clone());
            if let Some(folder) = start.and_then(|start| ui::choose_folder(window, &start)) {
                apply(window, Setting::ModelsDir(Some(folder)));
            }
        }
        Action::ChooseModelFile => {
            if let Some(file) = ui::choose_model_file(window) {
                apply(window, Setting::ModelPath(Some(file)));
            }
        }
        Action::ChooseMemoryExport => {
            let save = ui::SaveAs {
                title: MEMORY_EXPORT_TITLE,
                kind: ui::FileKind {
                    label: MEMORY_EXPORT_LABEL,
                    pattern: MEMORY_EXPORT_PATTERN,
                },
                name: MEMORY_EXPORT_NAME,
                extension: MEMORY_EXPORT_EXTENSION,
            };
            if let Some(file) = ui::choose_save_path(window, save) {
                dispatch(window, UiEvent::ExportMemory(file));
            }
        }
        Action::ChooseMemoryImport => {
            let kind = ui::FileKind {
                label: MEMORY_EXPORT_LABEL,
                pattern: MEMORY_EXPORT_PATTERN,
            };
            if let Some(file) = ui::choose_file(window, kind) {
                dispatch(window, UiEvent::ImportMemory(file));
            }
        }
    }
}

fn defer_click(window: HWND, id: i32) {
    unsafe {
        let _ = PostMessageW(Some(window), WM_CLICKED, WPARAM(id as usize), LPARAM(0));
    }
}

fn field_control(window: HWND, field: Field) -> HWND {
    unsafe { GetDlgItem(Some(window), field.id()) }.unwrap_or_default()
}

fn set_field_text(window: HWND, field: Field, text: &str) {
    let text = wide(&text.replace('\n', "\r"));
    unsafe {
        let _ = SetWindowTextW(field_control(window, field), PCWSTR(text.as_ptr()));
    }
}

fn restyle_fields(window: HWND) {
    let Some((theme, scale)) = read(|model| (model.theme, model.scale)) else {
        return;
    };
    for field in [
        Field::Facts,
        Field::Paste,
        Field::Search,
        Field::Calendar,
        Field::Hide,
    ] {
        field::style(field_control(window, field), &theme, scale);
    }
}

fn save_about(window: HWND) {
    let tidied = Tidied::typed(&field::text(field_control(window, Field::Facts)));
    if let Some(note) = refused_note(&tidied) {
        update(|model| model.notice = Some(note));
        relayout(window);
        return;
    }
    let text = tidied.lines.join("\n");
    set_field_text(window, Field::Facts, &text);
    update(|model| model.notice = None);
    dispatch(window, UiEvent::SaveAbout(text));
}

fn save_calendar(window: HWND) {
    let link = field::text(field_control(window, Field::Calendar));
    if pith_core::parse_link(&link).is_ok() {
        set_field_text(window, Field::Calendar, "");
    }
    dispatch(window, UiEvent::SetCalendar(link));
}

fn save_hidden(window: HWND) {
    let word = field::text(field_control(window, Field::Hide));
    if !word.trim().is_empty() {
        set_field_text(window, Field::Hide, "");
        apply(window, Setting::HideTitle(word));
    }
}

fn choose_calendar_file(window: HWND) {
    let kind = ui::FileKind {
        label: CALENDAR_FILE_LABEL,
        pattern: CALENDAR_FILE_PATTERN,
    };
    if let Some(file) = ui::choose_file(window, kind) {
        dispatch(
            window,
            UiEvent::SetCalendar(file.to_string_lossy().into_owned()),
        );
    }
}

fn unsaved_without(typed: &str, saved: &[String], removed: &str) -> Option<String> {
    if Tidied::typed(typed).lines == saved {
        return None;
    }
    let kept: Vec<&str> = typed
        .split(['\r', '\n'])
        .filter(|line| !line.is_empty() && Tidied::typed(line).lines != [removed])
        .collect();
    Some(kept.join(
        "
",
    ))
}

fn forget_line(window: HWND, index: usize) {
    let Some(saved) = read(|model| model.overview.about.lines.clone()) else {
        return;
    };
    let Some(removed) = saved.get(index) else {
        return;
    };
    let typed = field::text(field_control(window, Field::Facts));
    let unsaved = unsaved_without(&typed, &saved, removed);
    let mut lines = saved.clone();
    lines.remove(index);
    update(|model| model.notice = None);
    dispatch(
        window,
        UiEvent::SaveAbout(lines.join(
            "
",
        )),
    );
    if let Some(text) = unsaved {
        set_field_text(window, Field::Facts, &text);
    }
}

fn search_changed(window: HWND) {
    let text = field::text(field_control(window, Field::Search));
    if update(|model| model.search(text)) == Some(true) {
        relayout(window);
    }
}

fn review_import(window: HWND) {
    let text = field::text(field_control(window, Field::Paste));
    let Some(existing) = read(|model| model.overview.about.lines.clone()) else {
        return;
    };
    let review = Tidied::imported(&text, &existing);
    update(|model| model.review = Some(review));
    relayout(window);
}

fn skip_import(window: HWND, index: usize) {
    update(|model| {
        if let Some(review) = &mut model.review
            && index < review.lines.len()
        {
            review.lines.remove(index);
        }
    });
    relayout(window);
}

fn finish_import(window: HWND, keep: bool) {
    let review = update(|model| model.review.take()).flatten();
    set_field_text(window, Field::Paste, "");
    match review {
        Some(review) if keep && !review.lines.is_empty() => {
            dispatch(window, UiEvent::AddAbout(review.lines));
        }
        _ => relayout(window),
    }
}

fn slide(window: HWND, slider: HWND, released: bool) {
    let value = unsafe { SendMessageW(slider, TBM_GETPOS, None, None) }.0 as u8;
    if released {
        update(|model| model.preview = None);
        dispatch(window, UiEvent::Apply(Setting::GhostOpacity(value)));
        return;
    }
    update(|model| model.preview = Some(value));
    relayout(window);
}

fn recorded(window: HWND, packed: LPARAM) {
    let Some((binding, slot)) = read(|model| model.recording).flatten() else {
        return;
    };
    match interpret(packed) {
        Recorded::Cancel => {
            update(|model| model.recording = None);
            relayout(window);
        }
        Recorded::Clear => apply(window, Setting::Bind(binding, slot, None)),
        Recorded::Chord(chord) => apply(window, Setting::Bind(binding, slot, Some(chord))),
        Recorded::Unusable => {
            update(|model| model.notice = Some(UNUSABLE_KEY.to_string()));
            relayout(window);
        }
    }
}

fn recorder_lost_focus(window: HWND) {
    if update(|model| model.recording.take()).flatten().is_some() {
        unsafe {
            let _ = PostMessageW(Some(window), WM_RELAYOUT, WPARAM(0), LPARAM(0));
        }
    }
}

fn reveal(window: HWND, control: HWND) {
    if unsafe { GetDlgCtrlID(control) } < FIELD_ID {
        return;
    }
    let Some(margin) = read(|model| model.scale.px(REVEAL_MARGIN)) else {
        return;
    };
    let Some(by) = ui::reveal_in(window, control, margin) else {
        return;
    };
    if update(|model| model.scroll_by(by)) == Some(true) {
        relayout(window);
    }
}

fn scroll(window: HWND, wheel: i32) {
    let Some(scale) = read(|model| model.scale) else {
        return;
    };
    let by = ui::wheel_to_pixels(scale, wheel);
    if update(|model| model.scroll_by(by)) == Some(true) {
        relayout(window);
    }
}

fn typing_in_field() -> bool {
    let id = unsafe { GetDlgCtrlID(GetFocus()) };
    (FIELD_ID..PAGE_ID).contains(&id)
}

fn command(window: HWND, wparam: WPARAM, lparam: LPARAM) {
    let id = (wparam.0 & 0xFFFF) as i32;
    let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
    let control = HWND(lparam.0 as _);
    match code {
        _ if id == IDCANCEL.0 && lparam.0 == 0 && !typing_in_field() => unsafe {
            let _ = DestroyWindow(window);
        },
        BN_CLICKED => defer_click(window, id),
        EN_SETFOCUS if (FIELD_ID..PAGE_ID).contains(&id) => reveal(window, control),
        BN_SETFOCUS if !handing_focus_over() => reveal(window, control),
        EN_CHANGE if id == Field::Search.id() => search_changed(window),
        EN_CHANGE if (FIELD_ID..PAGE_ID).contains(&id) => field::refresh(control),
        BN_KILLFOCUS => recorder_lost_focus(window),
        slider::MOVED => slide(window, control, false),
        slider::RELEASED => slide(window, control, true),
        _ => {}
    }
}

fn dpi_changed(window: HWND, wparam: WPARAM, lparam: LPARAM) {
    update(|model| model.scale = ui::dpi_scale(wparam));
    ui::follow_suggested_rect(window, lparam);
    refresh_icons(window);
    relayout(window);
    restyle_fields(window);
    redraw(window);
}

fn resized(window: HWND, lparam: LPARAM) {
    let size = (
        (lparam.0 & 0xFFFF) as i32,
        ((lparam.0 >> 16) & 0xFFFF) as i32,
    );
    update(|model| model.viewport = size);
    relayout(window);
}

fn limit_size(window: HWND, lparam: LPARAM) {
    let Some(scale) = read(|model| model.scale) else {
        return;
    };
    let (wanted_width, wanted_height) = frame_for(scale, MIN_CLIENT);
    let room =
        ui::work_area(window).map_or((i32::MAX, i32::MAX), |work| (width(work), height(work)));
    let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
    info.ptMinTrackSize = POINT {
        x: wanted_width.min(room.0),
        y: wanted_height.min(room.1),
    };
}

fn backdrop_for(message: u32, control: HWND) -> Option<ui::Rgb> {
    read(|model| match message {
        WM_CTLCOLOREDIT => model.theme.palette.field,
        _ => model
            .layout
            .control(unsafe { GetDlgCtrlID(control) })
            .map_or(model.theme.palette.page, |placed| placed.backdrop),
    })
}

fn draw_control(lparam: LPARAM) {
    let item = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
    read(|model| draw_item(item, model));
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if ui::is_theme_change(message, wparam, lparam) {
        retheme(window);
        return LRESULT(0);
    }
    match message {
        WM_COMMAND => command(window, wparam, lparam),
        WM_DRAWITEM => {
            draw_control(lparam);
            return LRESULT(1);
        }
        WM_RECORDED => recorded(window, lparam),
        WM_CLICKED => click(window, wparam.0 as i32),
        WM_TIMER if wparam.0 == ui::motion::MOTION_TIMER => ui::motion::tick(),
        WM_RELAYOUT => relayout(window),
        WM_ERASEBKGND => {
            if !ui::painting() {
                paint_client(window, HDC(wparam.0 as _));
            }
            return LRESULT(1);
        }
        WM_CTLCOLORBTN | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
            if let Some(color) = backdrop_for(message, HWND(lparam.0 as _)) {
                return ui::brush_reply(color);
            }
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = ui::begin_paint(window, &mut paint);
            if let Some(field) = typing_in(window) {
                unsafe {
                    ExcludeClipRect(hdc, field.left, field.top, field.right, field.bottom);
                }
            }
            let area = paint.rcPaint;
            paint_with(
                window,
                hdc,
                area,
                (
                    |canvas: &ui::Canvas| draw_controls(window, canvas, hdc, area),
                    |buffer| print_fields(window, buffer, area),
                ),
            );
            unsafe {
                let _ = EndPaint(window, &paint);
            }
        }
        WM_PRINTCLIENT => paint_client(window, HDC(wparam.0 as _)),
        message if scrollbar::handles(message) => {
            scrollbar::handle(window, message, lparam);
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_MOUSEWHEEL => scroll(window, ((wparam.0 >> 16) as u16 as i16).into()),
        WM_SIZE if wparam.0 as u32 != SIZE_MINIMIZED => resized(window, lparam),
        WM_GETMINMAXINFO => limit_size(window, lparam),
        WM_DPICHANGED => dpi_changed(window, wparam, lparam),
        WM_ACTIVATE => {
            activated(window, wparam);
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_SETTINGCHANGE if is_animation_change(message, wparam, lparam) => {
            refresh_motion();
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_CLOSE => unsafe {
            let _ = DestroyWindow(window);
        },
        WM_DESTROY => {
            ui::motion::detach(window);
            emit(UiEvent::Closed);
        }
        WM_NCDESTROY => model::clear(),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn register(instance: HINSTANCE) {
    ui::register_class(&WNDCLASSW {
        hIcon: ui::class_icon(&Theme::detect()),
        hCursor: ui::arrow_cursor().unwrap_or_default(),
        ..ui::window_class(Some(procedure), instance, CLASS)
    });
}

fn place(window: HWND, scale: Scale) {
    let (frame_width, frame_height) = frame_for(scale, DEFAULT_CLIENT);
    let (frame_width, frame_height, left, top) = match ui::work_area(window) {
        Some(work) => {
            let shown = (
                frame_width.min(width(work) * ui::SCREEN_SHARE_PERCENT / 100),
                frame_height.min(height(work) * ui::SCREEN_SHARE_PERCENT / 100),
            );
            (
                shown.0,
                shown.1,
                work.left + (width(work) - shown.0) / 2,
                work.top + (height(work) - shown.1) / 2,
            )
        }
        None => (frame_width, frame_height, 0, 0),
    };
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            left,
            top,
            frame_width,
            frame_height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn create(
    config: &pith_core::Config,
    recommended: pith_core::ModelPreset,
    overview: &Overview,
) -> windows::core::Result<HWND> {
    let instance = ui::instance().unwrap_or_default();
    register(instance);
    slider::register(instance);
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            TITLE,
            WINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(instance),
            None,
        )?
    };
    let theme = Theme::detect();
    ui::apply_chrome(window, &theme);
    let scale = Scale(unsafe { GetDpiForWindow(window) }.max(BASE_DPI));
    let viewport = (scale.px(DEFAULT_CLIENT.0), scale.px(DEFAULT_CLIENT.1));
    model::install(Model::new(
        (config, recommended),
        overview,
        (theme, scale),
        viewport,
    ));
    ui::motion::attach(window);
    refresh_motion();
    refresh_icons(window);
    place(window, scale);
    relayout(window);
    unsafe {
        SendMessageW(
            window,
            WM_CHANGEUISTATE,
            Some(WPARAM(UIS_SET as usize | (UISF_HIDEFOCUS as usize) << 16)),
            None,
        );
        let _ = SetFocus(GetDlgItem(Some(window), NAV_ID).ok());
    }
    Ok(window)
}
