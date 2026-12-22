use std::cell::{Cell, RefCell};

use pith_core::log_once;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateRectRgn, DeleteObject, GetUpdateRgn, HDC, HRGN, IntersectRect, InvalidateRect,
    InvalidateRgn, RestoreDC, SaveDC, SetViewportOrgEx, ValidateRect,
};
use windows::Win32::UI::Controls::{TBM_SETPOS, TBM_SETRANGEMAX, TBM_SETRANGEMIN};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BeginDeferWindowPos, DeferWindowPos, DestroyWindow,
    EndDeferWindowPos, GetDlgCtrlID, GetDlgItem, HWND_TOP, IsWindowVisible, PRF_CLIENT,
    PRF_ERASEBKGND, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SendMessageW, SetWindowPos, SetWindowTextW, ShowWindow, WM_PRINTCLIENT,
    WM_SETREDRAW,
};
use windows::core::PCWSTR;

use super::layout::{Class, Face, Field, PAGE_ID, Placed};
use super::model::{Live, read, update};
use super::{Page, recorder, slider};
use crate::host::wide::wide;
use crate::ui::field;
use crate::ui::{Canvas, Parent, Rgb, height, request_draw, width};

const CHECKED: usize = 1;
const UNCHECKED: usize = 0;

struct Unrevealed {
    control: HWND,
    bounds: RECT,
    drawn: bool,
}

thread_local! {
    static HANDING_FOCUS_OVER: Cell<bool> = const { Cell::new(false) };
    static UNREVEALED: RefCell<Vec<Unrevealed>> = const { RefCell::new(Vec::new()) };
}

fn shown_controls(window: HWND) -> Vec<(HWND, RECT, bool)> {
    read(|model| {
        model
            .live
            .specs
            .iter()
            .map(|spec| {
                (
                    item(window, spec.id),
                    spec.bounds,
                    spec.face.class() == Class::Edit,
                )
            })
            .filter(|(control, ..)| {
                !control.is_invalid() && unsafe { IsWindowVisible(*control) }.as_bool()
            })
            .collect()
    })
    .unwrap_or_default()
}

pub fn typing_in(window: HWND) -> Option<RECT> {
    let focus = unsafe { GetFocus() };
    shown_controls(window)
        .into_iter()
        .find(|(control, _, edit)| *edit && *control == focus)
        .map(|(_, bounds, _)| bounds)
}

fn touched(window: HWND, area: RECT, edits: bool) -> Vec<(HWND, RECT)> {
    let typing = unsafe { GetFocus() };
    shown_controls(window)
        .into_iter()
        .filter(|(control, bounds, edit)| {
            let mut overlap = RECT::default();
            *edit == edits
                && !(*edit && *control == typing)
                && unsafe { IntersectRect(&mut overlap, bounds, &area) }.as_bool()
        })
        .map(|(control, bounds, _)| (control, bounds))
        .collect()
}

fn print(window: HWND, control: HWND, (hdc, flags): (HDC, i32), area: RECT) {
    unsafe {
        SendMessageW(
            control,
            WM_PRINTCLIENT,
            Some(WPARAM(hdc.0 as usize)),
            Some(LPARAM(flags as isize)),
        );
        if area == crate::ui::client_rect(window) {
            let _ = ValidateRect(Some(control), None);
        }
    }
}

fn print_at(window: HWND, (control, bounds): (HWND, RECT), (hdc, flags): (HDC, i32), area: RECT) {
    unsafe {
        let saved = SaveDC(hdc);
        let _ = SetViewportOrgEx(hdc, bounds.left, bounds.top, None);
        print(window, control, (hdc, flags), area);
        let _ = RestoreDC(hdc, saved);
    }
}

pub fn draw_controls(window: HWND, canvas: &Canvas, hdc: HDC, area: RECT) {
    for (control, bounds) in touched(window, area, false) {
        canvas.host((bounds.left, bounds.top), || {
            print_at(window, (control, bounds), (hdc, PRF_CLIENT), area);
        });
    }
}

pub fn print_fields(window: HWND, hdc: HDC, area: RECT) {
    for found in touched(window, area, true) {
        print_at(window, found, (hdc, PRF_CLIENT | PRF_ERASEBKGND), area);
    }
    draw_unrevealed(hdc);
}

fn draw_unrevealed(hdc: HDC) {
    UNREVEALED.with_borrow_mut(|held| {
        for entry in held {
            unsafe {
                let _ = SetViewportOrgEx(hdc, entry.bounds.left, entry.bounds.top, None);
            }
            request_draw(entry.control, hdc, false);
            unsafe {
                let _ = SetViewportOrgEx(hdc, 0, 0, None);
            }
            entry.drawn = true;
        }
    });
}

fn hold_back(control: HWND, bounds: RECT) {
    unsafe {
        let _ = ShowWindow(control, SW_HIDE);
    }
    UNREVEALED.with_borrow_mut(|held| {
        held.push(Unrevealed {
            control,
            bounds,
            drawn: false,
        });
    });
}

fn reveal() {
    for entry in UNREVEALED.take() {
        unsafe {
            let _ = SetWindowPos(
                entry.control,
                None,
                0,
                0,
                0,
                0,
                SWP_SHOWWINDOW
                    | SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOZORDER
                    | SWP_NOACTIVATE
                    | SWP_NOREDRAW,
            );
            if entry.drawn {
                let _ = ValidateRect(Some(entry.control), None);
            } else {
                let _ = InvalidateRect(Some(entry.control), None, false);
            }
        }
    }
}

pub fn handing_focus_over() -> bool {
    HANDING_FOCUS_OVER.get()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    id: i32,
    bounds: RECT,
    name: String,
    text: String,
    checked: bool,
    enabled: bool,
    face: Face,
    backdrop: Rgb,
}

impl Spec {
    fn of(placed: &Placed) -> Self {
        let item = &placed.item;
        let face = item.face.clone();
        Self {
            id: placed.id,
            bounds: placed.bounds,
            name: match face.class() {
                Class::Slider | Class::Label => item.name.clone(),
                _ => item.name.replace('&', "&&"),
            },
            text: match &face {
                Face::Field { text, .. } => text.replace('\n', "\r"),
                _ => String::new(),
            },
            checked: item.checked,
            enabled: item.enabled,
            face,
            backdrop: placed.backdrop,
        }
    }
}

pub fn plan() -> Vec<Spec> {
    read(|model| model.layout.controls.iter().map(Spec::of).collect()).unwrap_or_default()
}

pub fn is_page_control(id: i32) -> bool {
    id >= PAGE_ID
}

fn item(window: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(window), id) }.unwrap_or_default()
}

fn create(parent: &Parent, spec: &Spec) -> windows::core::Result<HWND> {
    match spec.face.class() {
        Class::Check => parent.check(spec.id, &spec.name, spec.bounds),
        Class::Radio { first } => parent.radio(spec.id, &spec.name, spec.bounds, first),
        Class::Push => {
            let button = parent.button(spec.id, &spec.name, spec.bounds)?;
            if matches!(spec.face, Face::Chip(_)) {
                recorder::attach(button);
            }
            Ok(button)
        }
        Class::Slider => slider::create(
            parent.hwnd,
            parent.instance,
            (spec.id, &spec.name),
            spec.bounds,
        ),
        Class::Label => parent.label(spec.id, &spec.name, spec.bounds),
        Class::Edit => {
            let single = matches!(
                spec.face,
                Face::Field {
                    field: Field::Search | Field::Calendar | Field::Hide,
                    ..
                }
            );
            let hint = match &spec.face {
                Face::Field { field, .. } => field.hint(),
                _ => None,
            };
            let edit = field::create(parent, spec.id, spec.bounds, (single, hint))?;
            if let Some((theme, scale)) = read(|model| (model.theme, model.scale)) {
                field::style(edit, &theme, scale);
            }
            Ok(edit)
        }
    }
}

fn set_text(control: HWND, text: &str) {
    let text = wide(text);
    unsafe {
        let _ = SetWindowTextW(control, PCWSTR(text.as_ptr()));
    }
}

fn keep_check(control: HWND, spec: &Spec) {
    if !matches!(spec.face.class(), Class::Check | Class::Radio { .. }) {
        return;
    }
    let state = if spec.checked { CHECKED } else { UNCHECKED };
    let shown = unsafe { SendMessageW(control, BM_GETCHECK, None, None) };
    if shown.0 != state as isize {
        unsafe {
            SendMessageW(control, BM_SETCHECK, Some(WPARAM(state)), None);
        }
    }
}

fn allow_redraw(window: HWND, allowed: bool) {
    unsafe {
        SendMessageW(
            window,
            WM_SETREDRAW,
            Some(WPARAM(usize::from(allowed))),
            None,
        );
    }
}

fn hold_redraw(window: HWND) -> HRGN {
    let pending = unsafe { CreateRectRgn(0, 0, 0, 0) };
    unsafe {
        GetUpdateRgn(window, pending, false);
    }
    allow_redraw(window, false);
    pending
}

fn release_redraw(window: HWND, pending: HRGN) {
    allow_redraw(window, true);
    unsafe {
        let _ = InvalidateRgn(window, Some(pending), false);
        let _ = DeleteObject(pending.into());
    }
}

fn sync(control: HWND, spec: &Spec, applied: bool, before: Option<&Spec>) {
    keep_check(control, spec);
    if before == Some(spec) {
        return;
    }
    let changed =
        |differs: fn(&Spec, &Spec) -> bool| before.is_none_or(|earlier| differs(earlier, spec));
    if changed(|earlier, now| earlier.enabled != now.enabled) {
        unsafe {
            let _ = EnableWindow(control, spec.enabled);
        }
    }
    match (spec.face.class(), &spec.face) {
        (Class::Edit, _) => {
            if !applied {
                set_text(control, &spec.text);
            }
        }
        _ if changed(|earlier, now| earlier.name != now.name) => set_text(control, &spec.name),
        _ => {}
    }
    if let (Class::Slider, &Face::Slider { value, low, high }) = (spec.face.class(), &spec.face)
        && changed(|earlier, now| earlier.face != now.face)
    {
        set_range(control, (value, low, high));
    }
}

fn set_range(control: HWND, (value, low, high): (i32, i32, i32)) {
    for (message, number) in [
        (TBM_SETRANGEMIN, low),
        (TBM_SETRANGEMAX, high),
        (TBM_SETPOS, value),
    ] {
        unsafe {
            SendMessageW(
                control,
                message,
                Some(WPARAM(0)),
                Some(LPARAM(number as isize)),
            );
        }
    }
}

fn focused_id(window: HWND) -> Option<i32> {
    let focus = unsafe { GetFocus() };
    let id = unsafe { GetDlgCtrlID(focus) };
    (id != 0 && item(window, id) == focus).then_some(id)
}

fn place(control: HWND, bounds: RECT) {
    unsafe {
        let _ = SetWindowPos(
            control,
            None,
            bounds.left,
            bounds.top,
            width(bounds),
            height(bounds),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn move_together(moves: &[(HWND, RECT)]) {
    if moves.is_empty() {
        return;
    }
    let Ok(mut batch) = (unsafe { BeginDeferWindowPos(moves.len() as i32) }) else {
        moves
            .iter()
            .for_each(|(control, bounds)| place(*control, *bounds));
        return;
    };
    for (control, bounds) in moves {
        let queued = unsafe {
            DeferWindowPos(
                batch,
                *control,
                None,
                bounds.left,
                bounds.top,
                width(*bounds),
                height(*bounds),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        match queued {
            Ok(next) => batch = next,
            Err(_) => {
                moves
                    .iter()
                    .for_each(|(control, bounds)| place(*control, *bounds));
                return;
            }
        }
    }
    unsafe {
        let _ = EndDeferWindowPos(batch);
    }
}

fn keep_order(window: HWND, specs: &[Spec], created: &[i32]) {
    let mut above: Option<HWND> = None;
    for spec in specs {
        let control = item(window, spec.id);
        if control.is_invalid() {
            continue;
        }
        if created.contains(&spec.id) {
            unsafe {
                let _ = SetWindowPos(
                    control,
                    Some(above.unwrap_or(HWND_TOP)),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOREDRAW,
                );
            }
        }
        above = Some(control);
    }
}

pub fn reconcile(
    window: HWND,
    instance: HINSTANCE,
    specs: &[Spec],
    settle: impl FnOnce(bool),
) -> bool {
    let page = read(|model| model.page).unwrap_or_default();
    let signature: Vec<(i32, Class)> = specs
        .iter()
        .map(|spec| (spec.id, spec.face.class()))
        .collect();
    let texts: Vec<(i32, String)> = specs
        .iter()
        .filter(|spec| spec.face.class() == Class::Edit)
        .map(|spec| (spec.id, spec.text.clone()))
        .collect();
    let live = Live {
        page,
        controls: signature.clone(),
        texts,
        specs: specs.to_vec(),
    };
    let previous = update(|model| std::mem::replace(&mut model.live, live)).unwrap_or_default();
    let same_page = previous.page == page;
    let kept = |id: i32, class: Class| {
        (same_page || !is_page_control(id)) && previous.controls.contains(&(id, class))
    };
    let focused = focused_id(window);
    let parent = Parent {
        hwnd: window,
        instance,
    };
    let mut rebuilt = false;
    let pending = hold_redraw(window);
    for (id, class) in &previous.controls {
        if !signature
            .iter()
            .any(|(next, now)| next == id && now == class)
            || !kept(*id, *class)
        {
            rebuilt = true;
            unsafe {
                let _ = DestroyWindow(item(window, *id));
            }
        }
    }
    let mut created = Vec::new();
    let mut failed = Vec::new();
    for spec in specs {
        if !kept(spec.id, spec.face.class()) {
            rebuilt = true;
            match create(&parent, spec) {
                Ok(control) => {
                    if same_page && spec.face.class() == Class::Push {
                        hold_back(control, spec.bounds);
                    }
                    created.push(spec.id);
                }
                Err(_) => failed.push((spec.id, spec.face.class())),
            }
        }
    }
    if !failed.is_empty() {
        log_once("a settings control could not be created and is retried on the next layout");
        update(|model| model.live.controls.retain(|entry| !failed.contains(entry)));
    }
    let mut moves = Vec::new();
    let mut touched = Vec::new();
    for spec in specs {
        let applied = previous.texts.contains(&(spec.id, spec.text.clone()));
        let before = kept(spec.id, spec.face.class())
            .then(|| previous.specs.iter().find(|earlier| earlier.id == spec.id))
            .flatten();
        let control = item(window, spec.id);
        if control.is_invalid() {
            continue;
        }
        if before.is_some_and(|earlier| earlier.bounds != spec.bounds) {
            moves.push((control, spec.bounds));
        }
        if before != Some(spec) {
            touched.push(control);
        }
        sync(control, spec, applied, before);
    }
    move_together(&moves);
    if !created.is_empty() {
        keep_order(window, specs, &created);
    }
    release_redraw(window, pending);
    restore_focus(window, (&previous, specs), (focused, page));
    for control in touched {
        unsafe {
            let _ = InvalidateRect(Some(control), None, false);
        }
    }
    settle(rebuilt);
    reveal();
    rebuilt
}

fn nearest_kept(earlier: &[Spec], now: &[Spec], id: i32) -> Option<i32> {
    let centre = |spec: &Spec| {
        (
            (spec.bounds.left + spec.bounds.right) / 2,
            (spec.bounds.top + spec.bounds.bottom) / 2,
        )
    };
    let gone = centre(earlier.iter().find(|spec| spec.id == id)?);
    earlier
        .iter()
        .filter(|spec| spec.id != id && now.iter().any(|next| next.id == spec.id && next.enabled))
        .min_by_key(|spec| {
            let (x, y) = centre(spec);
            (x - gone.0).abs() + (y - gone.1).abs()
        })
        .map(|spec| spec.id)
}

fn restore_focus(
    window: HWND,
    (previous, specs): (&Live, &[Spec]),
    (focused, page): (Option<i32>, Page),
) {
    let Some(id) = focused else {
        return;
    };
    let survives = specs.iter().any(|spec| spec.id == id);
    let left_page = is_page_control(id) && previous.page != page;
    let first_page = || {
        specs
            .iter()
            .find(|spec| is_page_control(spec.id))
            .map(|spec| spec.id)
    };
    let target = match (survives, left_page) {
        (true, false) => id,
        (false, false) => nearest_kept(&previous.specs, specs, id)
            .or_else(first_page)
            .unwrap_or(id),
        (_, true) => first_page().unwrap_or(id),
    };
    HANDING_FOCUS_OVER.set(true);
    crate::ui::focus_quietly(item(window, target));
    HANDING_FOCUS_OVER.set(false);
}
