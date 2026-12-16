use std::cell::Cell;

use pith_core::Keymap;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, EndPaint, HDC, HFONT, InvalidateRect, MapWindowPoints, PAINTSTRUCT,
    RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::Controls::RichEdit::{
    CFM_COLOR, CHARFORMAT2W, CHARFORMATW, EM_GETTEXTLENGTHEX, EM_SETBKGNDCOLOR, EM_SETCHARFORMAT,
    GETTEXTLENGTHEX, GTL_DEFAULT, SCF_ALL, SCF_DEFAULT,
};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_GETSEL};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, VK_RETURN, VK_TAB};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::layout::{HINT, Layout, build, keys_name, uses_tab};
use super::model::{self, Model, read, update};
use super::step::{Event, Step};
use super::view::{draw_item, paint_page};
use super::{Controls, DONE_ID, HINT_ID, KEYS_ID, PRACTICE_ID, PROGRESS_ID, STATUS_ID};
use crate::ui::{self, BASE_DPI, Parent, Role, S4, Scale, Theme, height, key_hints, rect, width};

const WINDOW: WINDOW_STYLE =
    WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0);
const CLASS: PCWSTR = w!("PithOnboarding");
const EDIT_STYLE: u32 = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_TABSTOP.0;
const SCREEN_TOP_DIVISOR: i32 = 3;
pub(super) const SCREEN_SHARE_PERCENT: i32 = 90;
const WHEEL_STEP: i32 = 120;
const PAGE_STEP: i32 = 96;
const PRACTICE_SUBCLASS_ID: usize = 0x5052_4143;
const UNICODE_CODEPAGE: u32 = 1200;
const BN_CLICKED_CODE: usize = 0;
const EN_SETFOCUS_CODE: usize = 0x100;
const EN_KILLFOCUS_CODE: usize = 0x200;
const BN_SETFOCUS_CODE: usize = 6;

thread_local! {
    static COMMAND: Cell<Option<Event>> = const { Cell::new(None) };
    static SUGGEST: Cell<bool> = const { Cell::new(false) };
    static FONT: Cell<Option<HFONT>> = const { Cell::new(None) };
    static PLACED: Cell<Option<Placed>> = const { Cell::new(None) };
}

pub fn take_command() -> Option<Event> {
    COMMAND.with(Cell::take)
}

pub fn take_suggest() -> bool {
    SUGGEST.with(Cell::take)
}

fn action_event() -> Event {
    if read(|model| model.step.is_failed()).unwrap_or(false) {
        Event::Retry
    } else {
        Event::Done
    }
}

fn caret_at_end(edit: HWND) -> bool {
    let (mut start, mut end) = (0u32, 0u32);
    unsafe {
        SendMessageW(
            edit,
            EM_GETSEL,
            Some(WPARAM(&mut start as *mut u32 as usize)),
            Some(LPARAM(&mut end as *mut u32 as isize)),
        );
    }
    let request = GETTEXTLENGTHEX {
        flags: GTL_DEFAULT,
        codepage: UNICODE_CODEPAGE,
    };
    let length = unsafe {
        SendMessageW(
            edit,
            EM_GETTEXTLENGTHEX,
            Some(WPARAM(&request as *const GETTEXTLENGTHEX as usize)),
            None,
        )
    };
    start == end && end as isize == length.0
}

fn dialog_code(code: LRESULT, lparam: LPARAM) -> LRESULT {
    let key = unsafe { (lparam.0 as *const MSG).as_ref() }
        .filter(|message| message.message == WM_KEYDOWN)
        .map(|message| message.wParam.0 as u16);
    match key {
        Some(key) if key == VK_TAB.0 => {
            LRESULT(code.0 & !((DLGC_WANTTAB | DLGC_WANTMESSAGE) as isize))
        }
        Some(key) if key == VK_RETURN.0 => LRESULT(code.0 | DLGC_WANTMESSAGE as isize),
        _ => code,
    }
}

unsafe extern "system" fn practice_procedure(
    edit: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let result = unsafe { DefSubclassProc(edit, message, wparam, lparam) };
    match message {
        WM_GETDLGCODE => return dialog_code(result, lparam),
        WM_LBUTTONUP if caret_at_end(edit) => SUGGEST.with(|flag| flag.set(true)),
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(edit, Some(practice_procedure), PRACTICE_SUBCLASS_ID);
        },
        _ => {}
    }
    result
}

fn redraw_status(window: HWND) {
    for id in [STATUS_ID, PROGRESS_ID] {
        if let Ok(control) = unsafe { GetDlgItem(Some(window), id as i32) } {
            redraw(control);
        }
    }
}

pub fn redraw(control: HWND) {
    unsafe {
        let _ = RedrawWindow(Some(control), None, None, RDW_INVALIDATE);
    }
}

pub fn paint_now(window: HWND) {
    unsafe {
        let _ = RedrawWindow(
            Some(window),
            None,
            None,
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
    }
}

pub fn release_font() {
    if let Some(font) = FONT.with(Cell::take) {
        unsafe {
            let _ = DeleteObject(font.into());
        }
    }
}

fn place(window: HWND, id: usize, bounds: RECT, visible: bool) {
    let control = unsafe { GetDlgItem(Some(window), id as i32) }.unwrap_or_default();
    let flags = if visible {
        SWP_SHOWWINDOW
    } else {
        SWP_HIDEWINDOW
    };
    unsafe {
        let _ = SetWindowPos(
            control,
            None,
            bounds.left,
            bounds.top,
            width(bounds),
            height(bounds),
            flags | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Placed {
    layout: Layout,
    shown: i32,
    progress: bool,
    practice: bool,
}

fn arrange(window: HWND, layout: &Layout, step: &Step, shown: i32, scale: Scale) {
    let practice = step.practice_enabled();
    let placed = Placed {
        layout: *layout,
        shown,
        progress: step.permille().is_some(),
        practice,
    };
    if PLACED.with(|cell| cell.replace(Some(placed))) == Some(placed) {
        redraw_status(window);
        return;
    }
    place(window, STATUS_ID, layout.status, true);
    place(
        window,
        PROGRESS_ID,
        layout.progress,
        step.permille().is_some(),
    );
    place(window, HINT_ID, layout.hint, practice);
    place(window, PRACTICE_ID, layout.practice, practice);
    place(window, KEYS_ID, layout.keys, true);
    place(window, DONE_ID, layout.done, true);
    let client = rect(0, 0, width(layout.client), shown);
    let (frame_width, frame_height) = ui::frame_size(client, WINDOW, scale.0);
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            0,
            0,
            frame_width,
            frame_height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

pub(super) fn frame_extra(natural: RECT, scale: Scale) -> i32 {
    ui::frame_size(natural, WINDOW, scale.0).1 - height(natural)
}

pub fn relayout(window: HWND) {
    let Some((natural, scale)) = read(|model| (build(model).client, model.scale)) else {
        return;
    };
    let extra = frame_extra(natural, scale);
    let Some(shown) = update(|model| model.fit(natural.bottom, extra)) else {
        return;
    };
    let Some((layout, step)) = read(|model| (build(model), model.step.clone())) else {
        return;
    };
    arrange(window, &layout, &step, shown, scale);
}

fn refresh_limit(window: HWND) -> bool {
    let Some(work) = ui::work_area(window) else {
        return false;
    };
    let limit = height(work) * SCREEN_SHARE_PERCENT / 100;
    update(|model| std::mem::replace(&mut model.limit, limit) != limit).unwrap_or(false)
}

fn work_area_changed(window: HWND) {
    if refresh_limit(window) {
        relayout(window);
    }
}

pub fn constrain(window: HWND, logical_client_height: i32) {
    let Some(scale) = read(|model| model.scale) else {
        return;
    };
    let client = rect(
        0,
        0,
        width(ui::client_rect(window)),
        scale.px(logical_client_height),
    );
    let limit = ui::frame_size(client, WINDOW, scale.0).1;
    update(|model| model.limit = limit);
    relayout(window);
}

fn scroll(window: HWND, wheel: i32) {
    let Some(scale) = read(|model| model.scale) else {
        return;
    };
    let by = -wheel * scale.px(PAGE_STEP) / WHEEL_STEP;
    if update(|model| model.scroll_by(by)) == Some(true) {
        relayout(window);
    }
}

fn reveal(window: HWND, control: HWND) {
    let mut bounds = RECT::default();
    unsafe {
        let _ = GetWindowRect(control, &mut bounds);
        let corners = std::slice::from_raw_parts_mut(&mut bounds as *mut RECT as *mut POINT, 2);
        MapWindowPoints(None, Some(window), corners);
    }
    let area = ui::client_rect(window);
    let Some(margin) = read(|model| model.scale.px(S4)) else {
        return;
    };
    let by = if bounds.top < margin {
        bounds.top - margin
    } else if bounds.bottom > area.bottom - margin {
        bounds.bottom - area.bottom + margin
    } else {
        return;
    };
    if update(|model| model.scroll_by(by)) == Some(true) {
        relayout(window);
    }
}

fn redraw_all(window: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(window), None, false);
    }
}

fn focus_changed(window: HWND, (id, code): (usize, usize), control: HWND) {
    if code == EN_SETFOCUS_CODE || code == BN_SETFOCUS_CODE {
        reveal(window, control);
    }
    if code == EN_SETFOCUS_CODE && id == PRACTICE_ID && caret_at_end(control) {
        SUGGEST.with(|flag| flag.set(true));
    }
    redraw_all(window);
}

fn style_practice(window: HWND, model: &Model) {
    let edit = unsafe { GetDlgItem(Some(window), PRACTICE_ID as i32) }.unwrap_or_default();
    let palette = &model.theme.palette;
    let format = CHARFORMAT2W {
        Base: CHARFORMATW {
            cbSize: size_of::<CHARFORMAT2W>() as u32,
            dwMask: CFM_COLOR,
            crTextColor: ui::colorref(palette.text),
            ..Default::default()
        },
        ..Default::default()
    };
    let font = ui::gdi_font(Role::Body, model.scale);
    unsafe {
        if let Some(font) = font {
            SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
        SendMessageW(
            edit,
            EM_SETBKGNDCOLOR,
            Some(WPARAM(0)),
            Some(LPARAM(ui::colorref(palette.field).0 as isize)),
        );
        for scope in [SCF_DEFAULT, SCF_ALL] {
            SendMessageW(
                edit,
                EM_SETCHARFORMAT,
                Some(WPARAM(scope as usize)),
                Some(LPARAM(&format as *const CHARFORMAT2W as isize)),
            );
        }
    }
    if let Some(old) = FONT.with(|cell| cell.replace(font)) {
        unsafe {
            let _ = DeleteObject(old.into());
        }
    }
}

fn refresh_icons(window: HWND) {
    if let Some((theme, dpi)) = read(|model| (model.theme, model.scale.0)) {
        ui::set_window_icons(window, &theme, dpi);
    }
}

fn activated(window: HWND, wparam: WPARAM) {
    let active = wparam.0 & 0xFFFF != WA_INACTIVE as usize;
    if let Some(theme) = read(|model| model.theme) {
        ui::set_caption_active(window, &theme, active);
    }
}

fn retheme(window: HWND) {
    let theme = Theme::detect();
    ui::apply_chrome(window, &theme);
    update(|model| model.theme = theme);
    refresh_icons(window);
    read(|model| style_practice(window, model));
    unsafe {
        let _ = RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

fn dpi_changed(window: HWND, wparam: WPARAM, lparam: LPARAM) {
    update(|model| model.scale = ui::dpi_scale(wparam));
    refresh_icons(window);
    read(|model| style_practice(window, model));
    refresh_limit(window);
    relayout(window);
    ui::follow_suggested_position(window, lparam);
}

fn practice_focused(window: HWND) -> bool {
    let edit = unsafe { GetDlgItem(Some(window), PRACTICE_ID as i32) }.unwrap_or_default();
    let focus = unsafe { GetFocus() };
    focus == edit
}

fn paint_client(window: HWND, hdc: HDC) {
    let focused = practice_focused(window);
    read(|model| {
        let layout = build(model);
        ui::paint(
            hdc,
            ui::client_rect(window),
            model.scale,
            model.theme.palette.page,
            |canvas| {
                paint_page(canvas, model, &layout, focused);
            },
        );
    });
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
    let (id, code) = (wparam.0 & 0xFFFF, (wparam.0 >> 16) & 0xFFFF);
    let command = match message {
        WM_COMMAND if (id == DONE_ID || id == IDOK.0 as usize) && code == BN_CLICKED_CODE => {
            Some(action_event())
        }
        WM_COMMAND if id == IDCANCEL.0 as usize && !practice_focused(window) => Some(Event::Close),
        WM_CLOSE => Some(Event::Close),
        _ => None,
    };
    if let Some(command) = command {
        COMMAND.with(|cell| cell.set(Some(command)));
        return LRESULT(0);
    }
    match message {
        WM_DRAWITEM => {
            read(|model| draw_item(unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) }, model));
            return LRESULT(1);
        }
        WM_ERASEBKGND => {
            if let Some(page) = read(|model| model.theme.palette.page) {
                return ui::erase(window, HDC(wparam.0 as _), page);
            }
            return LRESULT(1);
        }
        WM_CTLCOLOREDIT => {
            if let Some(field) = read(|model| model.theme.palette.field) {
                return ui::brush_reply(field);
            }
        }
        WM_CTLCOLORBTN | WM_CTLCOLORSTATIC => {
            if let Some(page) = read(|model| model.theme.palette.page) {
                return ui::brush_reply(page);
            }
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = ui::begin_paint(window, &mut paint);
            paint_client(window, hdc);
            unsafe {
                let _ = EndPaint(window, &paint);
            }
            return LRESULT(0);
        }
        WM_PRINTCLIENT => {
            paint_client(window, HDC(wparam.0 as _));
            return LRESULT(0);
        }
        WM_COMMAND
            if matches!(
                code,
                EN_SETFOCUS_CODE | EN_KILLFOCUS_CODE | BN_SETFOCUS_CODE
            ) =>
        {
            focus_changed(window, (id, code), HWND(lparam.0 as _));
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE | WM_WINDOWPOSCHANGED => {
            work_area_changed(window);
        }
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => {
            work_area_changed(window);
        }
        WM_ACTIVATE => {
            activated(window, wparam);
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_MOUSEWHEEL => {
            scroll(window, ((wparam.0 >> 16) as u16 as i16).into());
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            dpi_changed(window, wparam, lparam);
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            model::clear();
            PLACED.with(|cell| cell.set(None));
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn register(instance: HINSTANCE) -> windows::core::Result<()> {
    ui::register_class(&WNDCLASSW {
        hIcon: ui::class_icon(&Theme::detect()),
        hCursor: ui::arrow_cursor()?,
        ..ui::window_class(Some(procedure), instance, CLASS)
    });
    Ok(())
}

fn center(window: HWND) {
    let mut frame = RECT::default();
    unsafe {
        let _ = GetWindowRect(window, &mut frame);
    }
    let (frame_width, frame_height) = (width(frame), height(frame));
    let work = ui::work_area(window).unwrap_or(RECT {
        left: 0,
        top: 0,
        right: unsafe { GetSystemMetrics(SM_CXSCREEN) },
        bottom: unsafe { GetSystemMetrics(SM_CYSCREEN) },
    });
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            work.left + (width(work) - frame_width) / 2,
            work.top + (height(work) - frame_height) / SCREEN_TOP_DIVISOR,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn create(promise: String, keymap: &Keymap) -> windows::core::Result<Controls> {
    unsafe {
        let _ = LoadLibraryW(w!("Msftedit.dll"));
        let instance = ui::instance()?;
        register(instance)?;
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Pith"),
            WINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(instance),
            None,
        )?;
        populate(window, instance, promise, keymap).inspect_err(|_| {
            let _ = DestroyWindow(window);
        })
    }
}

fn populate(
    window: HWND,
    instance: HINSTANCE,
    promise: String,
    keymap: &Keymap,
) -> windows::core::Result<Controls> {
    unsafe {
        let theme = Theme::detect();
        ui::apply_chrome(window, &theme);
        let scale = Scale(GetDpiForWindow(window).max(BASE_DPI));
        let model = Model {
            theme,
            scale,
            step: Step::Preparing,
            promise,
            hints: key_hints(keymap),
            tried: Vec::new(),
            tab: uses_tab(keymap),
            scroll: 0,
            limit: i32::MAX,
            room: 0,
        };
        let layout = build(&model);
        let keys_name = keys_name(&model.hints, model.tab);
        model::install(model);
        refresh_icons(window);
        let parent = Parent {
            hwnd: window,
            instance,
        };
        let status = parent.label(STATUS_ID as i32, "", layout.status)?;
        let progress = parent.label(PROGRESS_ID as i32, "", layout.progress)?;
        let hint = parent.label(HINT_ID as i32, HINT, layout.hint)?;
        let practice = parent.child(
            w!("RICHEDIT50W"),
            "",
            EDIT_STYLE,
            PRACTICE_ID as i32,
            layout.practice,
        )?;
        ui::make_opaque(practice);
        let _ = SetWindowSubclass(practice, Some(practice_procedure), PRACTICE_SUBCLASS_ID, 0);
        let keys = parent.label(KEYS_ID as i32, &keys_name, layout.keys)?;
        let done = parent.button(DONE_ID as i32, Step::Preparing.action_label(), layout.done)?;
        read(|model| style_practice(window, model));
        refresh_limit(window);
        relayout(window);
        center(window);
        Ok(Controls {
            window,
            status,
            progress,
            hint,
            practice,
            keys,
            done,
        })
    }
}
