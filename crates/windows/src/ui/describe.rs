use std::cell::RefCell;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CAccPropServices, IAccPropServices, PROPID_ACC_ROLE, PROPID_ACC_STATE,
};

const CLIENT_OBJECT: u32 = 0xFFFF_FFFC;
const SELF_CHILD: u32 = 0;
const STATE_CHECKED: i32 = 0x10;
const STATE_NONE: i32 = 0;

thread_local! {
    static SERVICES: RefCell<Option<IAccPropServices>> = const { RefCell::new(None) };
}

fn services() -> Option<IAccPropServices> {
    SERVICES.with(|cell| {
        let mut held = cell.borrow_mut();
        if held.is_none() {
            *held = unsafe { CoCreateInstance(&CAccPropServices, None, CLSCTX_INPROC_SERVER) }.ok();
        }
        held.clone()
    })
}

pub fn announce(hwnd: HWND, role: u32, checked: bool) {
    let Some(services) = services() else {
        return;
    };
    let state = if checked { STATE_CHECKED } else { STATE_NONE };
    unsafe {
        let _ = services.SetHwndProp(
            hwnd,
            CLIENT_OBJECT,
            SELF_CHILD,
            PROPID_ACC_ROLE,
            &VARIANT::from(role as i32),
        );
        let _ = services.SetHwndProp(
            hwnd,
            CLIENT_OBJECT,
            SELF_CHILD,
            PROPID_ACC_STATE,
            &VARIANT::from(state),
        );
    }
}

pub fn forget(hwnd: HWND) {
    if let Some(services) = services() {
        unsafe {
            let _ = services.ClearHwndProps(
                hwnd,
                CLIENT_OBJECT,
                SELF_CHILD,
                &[PROPID_ACC_ROLE, PROPID_ACC_STATE],
            );
        }
    }
}
