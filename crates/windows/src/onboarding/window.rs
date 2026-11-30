use std::cell::Cell;

use pith_core::Keymap;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, DeleteObject, EndPaint, HDC, HFONT, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_INVALIDATE,
    RedrawWindow,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::Controls::RichEdit::{
    CFM_COLOR, CHARFORMAT2W, CHARFORMATW, EM_SETBKGNDCOLOR, EM_SETCHARFORMAT, SCF_ALL, SCF_DEFAULT,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::layout::{DONE_LABEL, HINT, Layout, build, keys_name, uses_tab};
use super::model::{self, Model, read, update};
use super::step::{Event, Step};
use super::view::{draw_item, paint_page};
use super::{Controls, DONE_ID, HINT_ID, KEYS_ID, PRACTICE_ID, PROGRESS_ID, STATUS_ID};
use crate::ui::{self, BASE_DPI, Parent, Role, Scale, Theme, height, key_hints, width};

const WINDOW: WINDOW_STYLE =
    WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0);
const CLASS: PCWSTR = w!("PithOnboarding");
const EDIT_STYLE: u32 = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_TABSTOP.0;
const SCREEN_TOP_DIVISOR: i32 = 3;

thread_local! {
    static COMMAND: Cell<Option<Event>> = const { Cell::new(None) };
    static FONT: Cell<Option<HFONT>> = const { Cell::new(None) };
}

pub fn take_command() -> Option<Event> {
    COMMAND.with(Cell::take)
}

pub fn redraw(control: HWND) {
    unsafe {
        let _ = RedrawWindow(Some(control), None, None, RDW_INVALIDATE);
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

fn arrange(window: HWND, layout: &Layout, step: &Step, scale: Scale) {
    let practice = step.practice_enabled();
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
    let (frame_width, frame_height) = ui::frame_size(layout.client, WINDOW, scale.0);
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

pub fn relayout(window: HWND) {
    let Some((layout, step, scale)) = read(|model| (build(model), model.step.clone(), model.scale))
    else {
        return;
    };
    arrange(window, &layout, &step, scale);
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
            Some(LPARAM(ui::colorref(palette.page).0 as isize)),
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
    relayout(window);
    ui::follow_suggested_position(window, lparam);
}

fn paint_client(window: HWND, hdc: HDC) {
    read(|model| {
        let layout = build(model);
        ui::paint(hdc, ui::client_rect(window), model.scale, |canvas| {
            paint_page(canvas, model, &layout);
        });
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
    let command = match message {
        WM_COMMAND if wparam.0 & 0xFFFF == DONE_ID => Some(Event::Done),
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
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(window, &mut paint) };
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
        WM_DPICHANGED => {
            dpi_changed(window, wparam, lparam);
            return LRESULT(0);
        }
        WM_NCDESTROY => model::clear(),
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

fn center(window: HWND, layout: &Layout, scale: Scale) {
    let (frame_width, frame_height) = ui::frame_size(layout.client, WINDOW, scale.0);
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            (GetSystemMetrics(SM_CXSCREEN) - frame_width) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - frame_height) / SCREEN_TOP_DIVISOR,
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
            w!("Welcome to Pith"),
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
        let keys = parent.label(KEYS_ID as i32, &keys_name, layout.keys)?;
        let done = parent.button(DONE_ID as i32, DONE_LABEL, layout.done)?;
        read(|model| style_practice(window, model));
        relayout(window);
        center(window, &layout, scale);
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
