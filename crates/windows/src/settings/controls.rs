use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::{TBM_SETPOS, TBM_SETRANGEMAX, TBM_SETRANGEMIN};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, DestroyWindow, GetDlgCtrlID, GetDlgItem, SWP_NOACTIVATE,
    SWP_NOZORDER, SendMessageW, SetWindowPos, SetWindowTextW,
};
use windows::core::PCWSTR;

use super::layout::{Class, Face, Field, PAGE_ID, Placed};
use super::model::{Live, read, update};
use super::{recorder, slider};
use crate::system::wide::wide;
use crate::ui::field;
use crate::ui::{Parent, Rgb, height, width};

const CHECKED: usize = 1;
const UNCHECKED: usize = 0;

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
                    field: Field::Search,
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

fn sync(control: HWND, spec: &Spec, applied: bool, before: Option<&Spec>) {
    keep_check(control, spec);
    if before == Some(spec) {
        return;
    }
    let changed =
        |differs: fn(&Spec, &Spec) -> bool| before.is_none_or(|earlier| differs(earlier, spec));
    if changed(|earlier, now| earlier.bounds != now.bounds) {
        unsafe {
            let _ = SetWindowPos(
                control,
                None,
                spec.bounds.left,
                spec.bounds.top,
                width(spec.bounds),
                height(spec.bounds),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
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
    if before.is_some() {
        unsafe {
            let _ = InvalidateRect(Some(control), None, false);
        }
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

pub fn reconcile(window: HWND, instance: HINSTANCE, specs: &[Spec]) {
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
    let rebuilt = previous.controls != signature;
    let survives = |spec: &Spec| {
        !rebuilt
            || (!is_page_control(spec.id) && previous.controls.iter().any(|(id, _)| *id == spec.id))
    };
    let focused = focused_id(window);
    let parent = Parent {
        hwnd: window,
        instance,
    };
    if rebuilt {
        for (id, _) in previous
            .controls
            .iter()
            .filter(|(id, _)| is_page_control(*id) || !signature.iter().any(|(kept, _)| kept == id))
        {
            unsafe {
                let _ = DestroyWindow(item(window, *id));
            }
        }
        for spec in specs {
            if !survives(spec) {
                let _ = create(&parent, spec);
            }
        }
    }
    for spec in specs {
        let applied = previous.texts.contains(&(spec.id, spec.text.clone()));
        let before = survives(spec)
            .then(|| previous.specs.iter().find(|earlier| earlier.id == spec.id))
            .flatten();
        sync(item(window, spec.id), spec, applied, before);
    }
    let first_page = specs.iter().find(|spec| is_page_control(spec.id));
    let target = focused.map(|id| {
        let survives = specs.iter().any(|spec| spec.id == id);
        let left_page = is_page_control(id) && previous.page != page;
        match first_page {
            Some(spec) if left_page || !survives => spec.id,
            _ => id,
        }
    });
    if let Some(id) = target {
        unsafe {
            let _ = SetFocus(Some(item(window, id)));
        }
    }
}
