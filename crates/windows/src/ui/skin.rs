use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{EndPaint, HDC, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Accessibility::UiaRootObjectId;
use windows::Win32::UI::Controls::{
    BST_CHECKED, DRAWITEMSTRUCT, ODA_DRAWENTIRE, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT,
    ODS_SELECTED, ODT_BUTTON,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, IsWindowEnabled, SetFocus,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_GETSTATE, BM_SETCHECK, BN_CLICKED, BST_PUSHED, DLGC_RADIOBUTTON, GW_HWNDNEXT,
    GW_HWNDPREV, GWL_STYLE, GetDlgCtrlID, GetParent, GetWindow, GetWindowLongPtrW, SendMessageW,
    SetWindowLongPtrW, UISF_HIDEFOCUS, WM_COMMAND, WM_CTLCOLORBTN, WM_DRAWITEM, WM_ERASEBKGND,
    WM_GETDLGCODE, WM_GETOBJECT, WM_NCDESTROY, WM_PAINT, WM_PRINTCLIENT, WM_QUERYUISTATE,
    WM_SETFOCUS, WS_GROUP, WS_TABSTOP,
};

use super::backdrop::{begin_paint, erase_as_parent_says};
use super::choice::provider_for;
use super::motion::{self, Channel};
use super::window::client_rect;

const SUBCLASS_ID: usize = 0x534B_494E;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Check,
    Radio,
}

thread_local! {
    static CHECKED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static RADIOS: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static QUIET_FOCUS: Cell<bool> = const { Cell::new(false) };
}

pub fn focus_quietly(hwnd: HWND) {
    QUIET_FOCUS.set(true);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
    QUIET_FOCUS.set(false);
}

fn is_checked(hwnd: HWND) -> bool {
    CHECKED.with(|checked| checked.borrow().contains(&(hwnd.0 as isize)))
}

fn set_checked(hwnd: HWND, on: bool, kind: usize) {
    let channel = if kind == Kind::Radio as usize {
        Channel::Choice
    } else {
        Channel::Check
    };
    motion::retarget(hwnd, channel, on);
    CHECKED.with(|checked| {
        let mut checked = checked.borrow_mut();
        if on {
            checked.insert(hwnd.0 as isize);
        } else {
            checked.remove(&(hwnd.0 as isize));
        }
    });
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn set_tab_stop(hwnd: HWND, on: bool) {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) };
    let wanted = if on {
        style | WS_TABSTOP.0 as isize
    } else {
        style & !(WS_TABSTOP.0 as isize)
    };
    if wanted != style {
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_STYLE, wanted);
        }
    }
}

fn is_radio(hwnd: HWND) -> bool {
    RADIOS.with(|radios| radios.borrow().contains(&(hwnd.0 as isize)))
}

fn starts_group(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) };
    style as u32 & WS_GROUP.0 != 0
}

fn group_of(hwnd: HWND) -> Vec<HWND> {
    let mut first = hwnd;
    while !starts_group(first) {
        match unsafe { GetWindow(first, GW_HWNDPREV) } {
            Ok(previous) if is_radio(previous) => first = previous,
            _ => break,
        }
    }
    let mut members = vec![first];
    let mut last = first;
    while let Ok(next) = unsafe { GetWindow(last, GW_HWNDNEXT) } {
        if !is_radio(next) || starts_group(next) {
            break;
        }
        members.push(next);
        last = next;
    }
    members
}

fn retab_group(hwnd: HWND) {
    let members = group_of(hwnd);
    let any_checked = members.iter().any(|member| is_checked(*member));
    for (index, member) in members.into_iter().enumerate() {
        set_tab_stop(
            member,
            if any_checked {
                is_checked(member)
            } else {
                index == 0
            },
        );
    }
}

fn notify_clicked(hwnd: HWND) {
    let id = unsafe { GetDlgCtrlID(hwnd) } as u16 as usize;
    if let Ok(parent) = unsafe { GetParent(hwnd) } {
        unsafe {
            SendMessageW(
                parent,
                WM_COMMAND,
                Some(WPARAM(id | (BN_CLICKED as usize) << 16)),
                Some(LPARAM(hwnd.0 as isize)),
            );
        }
    }
}

fn focus_cue_hidden(hwnd: HWND) -> bool {
    let state = unsafe { SendMessageW(hwnd, WM_QUERYUISTATE, None, None) };
    state.0 as u32 & UISF_HIDEFOCUS != 0
}

fn item_state(hwnd: HWND, pressed: bool) -> u32 {
    let mut flags = 0;
    if pressed {
        flags |= ODS_SELECTED.0;
    }
    if unsafe { GetFocus() } == hwnd {
        flags |= ODS_FOCUS.0;
    }
    if !unsafe { IsWindowEnabled(hwnd) }.as_bool() {
        flags |= ODS_DISABLED.0;
    }
    if focus_cue_hidden(hwnd) {
        flags |= ODS_NOFOCUSRECT.0;
    }
    flags
}

pub fn request_draw(hwnd: HWND, hdc: HDC, pressed: bool) {
    let bounds = client_rect(hwnd);
    let id = unsafe { GetDlgCtrlID(hwnd) };
    let item = DRAWITEMSTRUCT {
        CtlType: ODT_BUTTON,
        CtlID: id as u32,
        itemAction: ODA_DRAWENTIRE,
        itemState: windows::Win32::UI::Controls::ODS_FLAGS(item_state(hwnd, pressed)),
        hwndItem: hwnd,
        hDC: hdc,
        rcItem: bounds,
        ..Default::default()
    };
    if let Ok(parent) = unsafe { GetParent(hwnd) } {
        unsafe {
            SendMessageW(
                parent,
                WM_DRAWITEM,
                Some(WPARAM(id as usize)),
                Some(LPARAM(&item as *const DRAWITEMSTRUCT as isize)),
            );
        }
    }
}

fn is_pushed(hwnd: HWND) -> bool {
    let state = unsafe { SendMessageW(hwnd, BM_GETSTATE, None, None) };
    state.0 as u32 & BST_PUSHED != 0
}

fn paint(hwnd: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let hdc = begin_paint(hwnd, &mut paint);
    request_draw(hwnd, hdc, is_pushed(hwnd));
    unsafe {
        let _ = EndPaint(hwnd, &paint);
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    kind: usize,
) -> LRESULT {
    match message {
        BM_GETCHECK => return LRESULT(isize::from(is_checked(hwnd))),
        BM_SETCHECK => {
            let on = wparam.0 == BST_CHECKED.0 as usize;
            set_checked(hwnd, on, kind);
            if kind == Kind::Radio as usize {
                retab_group(hwnd);
            }
            return LRESULT(0);
        }
        WM_SETFOCUS if kind == Kind::Radio as usize => {
            let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
            if !is_checked(hwnd) && !QUIET_FOCUS.get() && unsafe { GetCapture() } != hwnd {
                notify_clicked(hwnd);
            }
            return result;
        }
        WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
            let kind = if kind == Kind::Radio as usize {
                Kind::Radio
            } else {
                Kind::Check
            };
            return provider_for(hwnd, kind, wparam, lparam);
        }
        WM_GETDLGCODE => {
            let code = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
            let radio = kind == Kind::Radio as usize;
            return LRESULT(code.0 | if radio { DLGC_RADIOBUTTON as isize } else { 0 });
        }
        WM_PAINT => {
            paint(hwnd);
            return LRESULT(0);
        }
        WM_PRINTCLIENT => {
            request_draw(hwnd, HDC(wparam.0 as _), is_pushed(hwnd));
            return LRESULT(0);
        }
        WM_ERASEBKGND => return erase_as_parent_says(hwnd, HDC(wparam.0 as _), WM_CTLCOLORBTN),
        WM_NCDESTROY => {
            CHECKED.with(|checked| checked.borrow_mut().remove(&(hwnd.0 as isize)));
            RADIOS.with(|radios| radios.borrow_mut().remove(&(hwnd.0 as isize)));
            motion::forget(hwnd);
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID);
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

pub fn attach(hwnd: HWND, kind: Kind) {
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID, kind as usize);
    }
    if kind == Kind::Radio {
        RADIOS.with(|radios| radios.borrow_mut().insert(hwnd.0 as isize));
        retab_group(hwnd);
    }
}
