use std::cell::RefCell;
use std::collections::HashSet;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{EndPaint, HDC, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Controls::{
    BST_CHECKED, DRAWITEMSTRUCT, ODA_DRAWENTIRE, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT,
    ODS_SELECTED, ODT_BUTTON,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_GETSTATE, BM_SETCHECK, BST_PUSHED, DLGC_RADIOBUTTON, GetDlgCtrlID, GetParent,
    SendMessageW, UISF_HIDEFOCUS, WM_CTLCOLORBTN, WM_DRAWITEM, WM_ERASEBKGND, WM_GETDLGCODE,
    WM_NCDESTROY, WM_PAINT, WM_PRINTCLIENT, WM_QUERYUISTATE,
};

use super::backdrop::{begin_paint, erase_as_parent_says};
use super::describe::{announce, forget};
use super::window::client_rect;

const SUBCLASS_ID: usize = 0x534B_494E;

const ROLE_CHECK_BUTTON: u32 = 44;
const ROLE_RADIO_BUTTON: u32 = 45;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Check,
    Radio,
}

impl Kind {
    fn role(self) -> u32 {
        match self {
            Kind::Check => ROLE_CHECK_BUTTON,
            Kind::Radio => ROLE_RADIO_BUTTON,
        }
    }
}

thread_local! {
    static CHECKED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
}

fn is_checked(hwnd: HWND) -> bool {
    CHECKED.with(|checked| checked.borrow().contains(&(hwnd.0 as isize)))
}

fn set_checked(hwnd: HWND, kind: usize, on: bool) {
    CHECKED.with(|checked| {
        let mut checked = checked.borrow_mut();
        if on {
            checked.insert(hwnd.0 as isize);
        } else {
            checked.remove(&(hwnd.0 as isize));
        }
    });
    announce(hwnd, role_of(kind), on);
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn role_of(kind: usize) -> u32 {
    if kind == Kind::Radio as usize {
        Kind::Radio.role()
    } else {
        Kind::Check.role()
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
            set_checked(hwnd, kind, wparam.0 == BST_CHECKED.0 as usize);
            return LRESULT(0);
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
            forget(hwnd);
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID);
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

pub fn attach(hwnd: HWND, kind: Kind) {
    announce(hwnd, kind.role(), false);
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID, kind as usize);
    }
}
