use std::cell::Cell;

use unicode_segmentation::UnicodeSegmentation;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EndPaint, HDC, InvalidateRect, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_INVALIDATE, RedrawWindow,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{CAccPropServices, IAccPropServices, PROPID_ACC_NAME};
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::layout::{COPY_LABEL, FOOTER, HINT, LINE_SLACK, Layout, OPEN_LABEL, build};
use super::{AskEvent, MAX_ROWS, Model, Row, clear, emit, install, read, update};
use crate::overlay::set_capture_exclusion;
use crate::system::wide::wide;
use crate::ui::{
    self, BASE_DPI, Canvas, Corner, FOCUS_RING, Look, Parent, RADIUS_CONTROL, Rgb, Role, STROKE,
    Scale, Surface, Text, Theme, Tone, height, measure, paint_backdrop, rect, width,
};

const CLASS: PCWSTR = w!("PithAsk");
const WINDOW: WINDOW_STYLE =
    WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0);
const WINDOW_EX: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0);
const EDIT_ID: i32 = 100;
const COPY_ID: i32 = 101;
const STATUS_ID: i32 = 102;
const FOOTER_ID: i32 = 103;
const OPEN_ID: i32 = 110;
const ROW_ID: i32 = 120;
const ELLIPSIS: char = '\u{2026}';
const QUESTION_NAME: &str = "Ask Pith a question about this screen";
const COPY_NAME: &str = "Copy these sources to the clipboard";
const TOP_DIVISOR: i32 = 4;
const BN_CLICKED_CODE: usize = 0;
const EN_SETFOCUS_CODE: usize = 0x100;
const EN_KILLFOCUS_CODE: usize = 0x200;
const KEYS_SUBCLASS_ID: usize = 0x4153_4B53;
const CARRIAGE_RETURN: usize = 0x0D;
const ESCAPE: usize = 0x1B;

pub struct AskWindow {
    hwnd: HWND,
    edit: HWND,
}

fn surface(model: &Model) -> Surface {
    Surface {
        theme: model.theme,
        scale: model.scale,
        backdrop: model.theme.palette.page,
    }
}

fn paint_field(canvas: &Canvas, model: &Model, layout: &Layout, focused: bool) {
    let palette = &model.theme.palette;
    let shape = canvas.shape(layout.field, Corner::Control);
    canvas.fill_shape(shape, palette.field);
    canvas.stroke_shape(shape, palette.stroke_strong, model.scale.px(STROKE));
    if !focused {
        return;
    }
    let thickness = model.scale.px(FOCUS_RING);
    let reach = model.scale.px(RADIUS_CONTROL);
    let field = layout.field;
    canvas.fill(
        rect(
            field.left + reach,
            field.bottom - thickness,
            width(field) - 2 * reach,
            thickness,
        ),
        palette.accent.base,
    );
}

fn paint_page(canvas: &Canvas, model: &Model, layout: &Layout, focused: bool) {
    let palette = &model.theme.palette;
    canvas.clear(palette.page);
    paint_field(canvas, model, layout, focused);
}

fn paint_client(window: HWND, hdc: HDC) {
    let focused = unsafe { GetFocus() } == child(window, EDIT_ID);
    read(|model| {
        let layout = build(model.scale, model.rows.len());
        ui::paint(
            hdc,
            ui::client_rect(window),
            model.scale,
            model.theme.palette.page,
            |canvas| paint_page(canvas, model, &layout, focused),
        );
    });
}

fn child(window: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(window), id) }.unwrap_or_default()
}

fn shifted(bounds: RECT, within: RECT) -> RECT {
    rect(
        bounds.left - within.left,
        bounds.top - within.top,
        width(bounds),
        height(bounds),
    )
}

fn paint_row(canvas: &Canvas, model: &Model, index: usize) {
    let palette = &model.theme.palette;
    let layout = build(model.scale, model.rows.len());
    let (Some(row), Some(place), Some(excerpt)) = (
        model.rows.get(index),
        layout.rows.get(index),
        model.excerpts.get(index),
    ) else {
        return;
    };
    canvas.text(
        shifted(place.label, place.block),
        &row.label,
        Text::new(Role::BodyStrong, palette.text),
    );
    canvas.text(
        shifted(place.excerpt, place.block),
        excerpt,
        Text::new(Role::Caption, palette.text_secondary).wrapping(),
    );
}

fn draw_item(item: &DRAWITEMSTRUCT, model: &Model) {
    let surface = surface(model);
    let palette = &model.theme.palette;
    let id = item.CtlID as i32;
    if id == STATUS_ID {
        paint_backdrop(item, &surface, |canvas, local| {
            canvas.text(
                local,
                &model.status,
                Text::new(Role::Caption, palette.text_secondary),
            );
        });
    } else if id == FOOTER_ID {
        paint_backdrop(item, &surface, |canvas, local| {
            canvas.text(
                local,
                FOOTER,
                Text::new(Role::Caption, palette.text_tertiary),
            );
        });
    } else if (ROW_ID..ROW_ID + MAX_ROWS as i32).contains(&id) {
        paint_backdrop(item, &surface, |canvas, _| {
            paint_row(canvas, model, (id - ROW_ID) as usize);
        });
    } else if id == COPY_ID {
        ui::draw(
            item,
            &surface,
            Look::Button {
                tone: Tone::Standard,
                label: COPY_LABEL,
            },
        );
    } else if (OPEN_ID..OPEN_ID + MAX_ROWS as i32).contains(&id) {
        ui::draw(
            item,
            &surface,
            Look::Button {
                tone: Tone::Standard,
                label: OPEN_LABEL,
            },
        );
    }
}

fn place(control: HWND, bounds: windows::Win32::Foundation::RECT, visible: bool) {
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

fn fitted(scale: Scale, text: &str, area: RECT) -> String {
    let style = Text::new(Role::Caption, Rgb::BLACK).wrapping();
    let room = height(area) + scale.px(LINE_SLACK);
    let fits = |candidate: &str| measure(scale, candidate, style, width(area)).1 <= room;
    if fits(text) {
        return text.to_string();
    }
    let ends: Vec<usize> = text
        .grapheme_indices(true)
        .map(|(start, grapheme)| start + grapheme.len())
        .collect();
    let trimmed = |count: usize| {
        let kept = count.checked_sub(1).map_or("", |last| &text[..ends[last]]);
        format!("{}{ELLIPSIS}", kept.trim_end())
    };
    let (mut low, mut high) = (0, ends.len());
    while low < high {
        let middle = (low + high).div_ceil(2);
        if fits(&trimmed(middle)) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    trimmed(low)
}

fn set_name(control: HWND, name: &str) {
    let name = wide(name);
    unsafe {
        let _ = SetWindowTextW(control, PCWSTR(name.as_ptr()));
    }
}

fn row_name(index: usize, row: &Row) -> String {
    format!("Result {}: {}. {}", index + 1, row.label, row.excerpt)
}

fn open_name(index: usize, row: &Row) -> String {
    format!("{OPEN_LABEL} {}: {}", index + 1, row.label)
}

fn relayout(window: HWND) {
    let Some((layout, scale, rows, status)) = read(|model| {
        (
            build(model.scale, model.rows.len()),
            model.scale,
            model.rows.clone(),
            model.status.clone(),
        )
    }) else {
        return;
    };
    let excerpts: Vec<String> = rows
        .iter()
        .zip(&layout.rows)
        .map(|(row, place)| fitted(scale, &row.excerpt, place.excerpt))
        .collect();
    update(|model| model.excerpts = excerpts);
    place(child(window, STATUS_ID), layout.status, true);
    set_name(child(window, STATUS_ID), &status);
    place(child(window, EDIT_ID), layout.edit, true);
    place(child(window, COPY_ID), layout.copy, !layout.rows.is_empty());
    place(child(window, FOOTER_ID), layout.footer, true);
    for index in 0..MAX_ROWS {
        let row = rows.get(index);
        let bounds = layout.rows.get(index);
        place(
            child(window, ROW_ID + index as i32),
            bounds.map_or(layout.copy, |place| place.block),
            row.is_some(),
        );
        place(
            child(window, OPEN_ID + index as i32),
            bounds.map_or(layout.copy, |place| place.open),
            row.is_some_and(|row| row.open),
        );
        if let Some(row) = row {
            set_name(child(window, ROW_ID + index as i32), &row_name(index, row));
            set_name(
                child(window, OPEN_ID + index as i32),
                &open_name(index, row),
            );
        }
    }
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

fn restyle(window: HWND) {
    if let Some((theme, scale)) = read(|model| (model.theme, model.scale)) {
        ui::field::style(child(window, EDIT_ID), &theme, scale);
        ui::set_window_icons(window, &theme, scale.0);
    }
}

fn retheme(window: HWND) {
    let theme = Theme::detect();
    ui::apply_chrome(window, &theme);
    update(|model| model.theme = theme);
    restyle(window);
    unsafe {
        let _ = RedrawWindow(Some(window), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

fn dpi_changed(window: HWND, wparam: WPARAM, lparam: LPARAM) {
    update(|model| model.scale = ui::dpi_scale(wparam));
    restyle(window);
    ui::follow_suggested_position(window, lparam);
    relayout(window);
}

fn button_clicked(id: i32) -> Option<AskEvent> {
    match id {
        COPY_ID => Some(AskEvent::Copy),
        id if (OPEN_ID..OPEN_ID + MAX_ROWS as i32).contains(&id) => {
            Some(AskEvent::Open((id - OPEN_ID) as usize))
        }
        _ => None,
    }
}

fn focused_button() -> Option<AskEvent> {
    button_clicked(unsafe { GetDlgCtrlID(GetFocus()) })
}

fn submitted(window: HWND) {
    let question = ui::field::text(child(window, EDIT_ID));
    if !question.trim().is_empty() {
        emit(AskEvent::Submit(question));
    }
}

unsafe extern "system" fn keys_procedure(
    edit: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => {
            emit(AskEvent::Closed);
            return LRESULT(0);
        }
        WM_KEYDOWN if wparam.0 == usize::from(VK_RETURN.0) => {
            if let Ok(window) = unsafe { GetParent(edit) } {
                submitted(window);
            }
            return LRESULT(0);
        }
        WM_CHAR if wparam.0 == CARRIAGE_RETURN || wparam.0 == ESCAPE => return LRESULT(0),
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(edit, Some(keys_procedure), KEYS_SUBCLASS_ID);
        },
        _ => {}
    }
    unsafe { DefSubclassProc(edit, message, wparam, lparam) }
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
    let (id, code) = ((wparam.0 & 0xFFFF) as i32, (wparam.0 >> 16) & 0xFFFF);
    match message {
        WM_CLOSE => {
            emit(AskEvent::Closed);
            return LRESULT(0);
        }
        WM_COMMAND if id == IDCANCEL.0 => {
            emit(AskEvent::Closed);
            return LRESULT(0);
        }
        WM_COMMAND if id == IDOK.0 => {
            match focused_button() {
                Some(event) => emit(event),
                None => submitted(window),
            }
            return LRESULT(0);
        }
        WM_COMMAND if code == BN_CLICKED_CODE => {
            if let Some(event) = button_clicked(id) {
                emit(event);
                return LRESULT(0);
            }
        }
        WM_COMMAND if code == EN_SETFOCUS_CODE || code == EN_KILLFOCUS_CODE => {
            unsafe {
                let _ = InvalidateRect(Some(window), None, false);
            }
            return LRESULT(0);
        }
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
        WM_ACTIVATE => {
            let active = wparam.0 & 0xFFFF != WA_INACTIVE as usize;
            if let Some(theme) = read(|model| model.theme) {
                ui::set_caption_active(window, &theme, active);
            }
        }
        WM_DPICHANGED => {
            dpi_changed(window, wparam, lparam);
            return LRESULT(0);
        }
        WM_NCDESTROY => clear(),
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

fn centre_on(window: HWND, anchor: HWND) {
    let mut frame = windows::Win32::Foundation::RECT::default();
    unsafe {
        let _ = GetWindowRect(window, &mut frame);
    }
    let Some(work) = ui::work_area(if anchor.is_invalid() { window } else { anchor }) else {
        return;
    };
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            work.left + (width(work) - width(frame)) / 2,
            work.top + (height(work) - height(frame)) / TOP_DIVISOR,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

thread_local! {
    static COM_READY: Cell<bool> = const { Cell::new(false) };
}

fn name_edit(edit: HWND, name: &str) {
    let name = wide(name);
    unsafe {
        if !COM_READY.with(|ready| ready.replace(true)) {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if let Ok(services) =
            CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER)
        {
            let _ = services.SetHwndPropStr(
                edit,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                PROPID_ACC_NAME,
                PCWSTR(name.as_ptr()),
            );
        }
    }
}

impl AskWindow {
    pub fn open(near: HWND, status: &str, hidden: bool) -> windows::core::Result<Self> {
        unsafe {
            let instance = ui::instance()?;
            register(instance)?;
            let hwnd = CreateWindowExW(
                WINDOW_EX,
                CLASS,
                w!("Ask Pith"),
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
            Self::populate(hwnd, instance, near, status, hidden).inspect_err(|_| {
                let _ = DestroyWindow(hwnd);
            })
        }
    }

    fn populate(
        hwnd: HWND,
        instance: HINSTANCE,
        near: HWND,
        status: &str,
        hidden: bool,
    ) -> windows::core::Result<Self> {
        unsafe {
            set_capture_exclusion(hwnd, hidden);
            let theme = Theme::detect();
            ui::apply_chrome(hwnd, &theme);
            let scale = Scale(GetDpiForWindow(hwnd).max(BASE_DPI));
            install(Model {
                theme,
                scale,
                status: status.to_string(),
                rows: Vec::new(),
                excerpts: Vec::new(),
            });
            let layout = build(scale, 0);
            let parent = Parent { hwnd, instance };
            parent.label(STATUS_ID, status, layout.status)?;
            let edit = ui::field::create(&parent, EDIT_ID, layout.edit, (true, Some(HINT)))?;
            let _ = SetWindowSubclass(edit, Some(keys_procedure), KEYS_SUBCLASS_ID, 0);
            name_edit(edit, QUESTION_NAME);
            for index in 0..MAX_ROWS {
                parent.label(ROW_ID + index as i32, "", layout.copy)?;
            }
            for index in 0..MAX_ROWS {
                parent.button(OPEN_ID + index as i32, OPEN_LABEL, layout.copy)?;
            }
            let copy = parent.button(COPY_ID, COPY_LABEL, layout.copy)?;
            set_name(copy, COPY_NAME);
            parent.label(FOOTER_ID, FOOTER, layout.footer)?;
            let panel = Self { hwnd, edit };
            restyle(hwnd);
            relayout(hwnd);
            centre_on(hwnd, near);
            panel.reveal();
            Ok(panel)
        }
    }

    fn reveal(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.edit));
        }
    }

    pub fn focus(&self) {
        self.reveal();
    }

    pub fn is_foreground(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd }
    }

    pub fn hide_from_capture(&self, hidden: bool) {
        set_capture_exclusion(self.hwnd, hidden);
    }

    pub fn is_open(&self) -> bool {
        unsafe { IsWindow(Some(self.hwnd)) }.as_bool()
    }

    pub fn handles(&self, message: &MSG) -> bool {
        self.is_open() && unsafe { IsDialogMessageW(self.hwnd, message) }.as_bool()
    }

    pub fn show(&self, status: &str, rows: Vec<Row>) {
        update(|model| {
            model.status = status.to_string();
            model.rows = rows.into_iter().take(MAX_ROWS).collect();
        });
        relayout(self.hwnd);
    }

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
