use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::common::wide;

pub(crate) const ES_MULTILINE: u32 = 0x0004;
pub(crate) const ES_AUTOVSCROLL: u32 = 0x0040;
pub(crate) const ES_PASSWORD: u32 = 0x0020;
pub(crate) const ES_AUTOHSCROLL: u32 = 0x0080;

pub(crate) static SUGGEST_CHORDS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static TABS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static SHIFTED_PASTES: AtomicUsize = AtomicUsize::new(0);

static PASTE_DELAY_MS: AtomicU64 = AtomicU64::new(0);
static SENT: Mutex<Vec<String>> = Mutex::new(Vec::new());
const ORIGINAL_PROCEDURE: PCWSTR = w!("PithE2EOriginalProcedure");
static CHAT_PROCEDURE: AtomicIsize = AtomicIsize::new(0);
static EDIT_PROCEDURE: AtomicIsize = AtomicIsize::new(0);

const PINNED: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0);

fn is_down(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

#[derive(Clone, Copy)]
pub(crate) struct Field {
    pub(crate) host: isize,
    pub(crate) edit: isize,
}

unsafe extern "system" fn host_procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_KEYDOWN
            if wparam.0 == usize::from(VK_SPACE.0) && is_down(VK_CONTROL) && is_down(VK_SHIFT) =>
        {
            SUGGEST_CHORDS.fetch_add(1, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == usize::from(VK_TAB.0) => {
            TABS.fetch_add(1, Ordering::SeqCst);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

pub(crate) fn spawn_test_window(title: &str, left: i32, top: i32, edit_style: u32) -> Field {
    spawn_window(title, left, top, PINNED, move |host, instance| unsafe {
        rich_edit(host, instance, edit_style, (10, 10, 860, 130))
    })
}

pub(crate) fn spawn_active_window(title: &str, left: i32, top: i32) -> Field {
    spawn_window(
        title,
        left,
        top,
        WS_EX_TOPMOST,
        move |host, instance| unsafe {
            let edit = rich_edit(
                host,
                instance,
                ES_MULTILINE | ES_AUTOVSCROLL,
                (10, 10, 860, 130),
            );
            count_tabs(edit);
            edit
        },
    )
}

pub(crate) fn spawn_single_line_window(title: &str, left: i32, top: i32) -> Field {
    spawn_window(title, left, top, WS_EX_TOPMOST, |host, instance| unsafe {
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL),
            10,
            10,
            860,
            24,
            Some(host),
            None,
            Some(instance),
            None,
        )
        .unwrap();
        count_tabs(edit);
        edit
    })
}

pub(crate) fn spawn_key_window(title: &str, left: i32, top: i32) -> Field {
    spawn_window(title, left, top, WS_EX_TOPMOST, |host, _| host)
}

unsafe extern "system" fn counting_edit(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_KEYDOWN && wparam.0 == usize::from(VK_TAB.0) {
        TABS.fetch_add(1, Ordering::SeqCst);
    }
    let original = unsafe { GetPropW(hwnd, ORIGINAL_PROCEDURE) }.0 as isize;
    unsafe {
        CallWindowProcW(
            std::mem::transmute::<isize, WNDPROC>(original),
            hwnd,
            message,
            wparam,
            lparam,
        )
    }
}

fn count_tabs(edit: HWND) {
    unsafe {
        let previous = SetWindowLongPtrW(edit, GWLP_WNDPROC, counting_edit as *const () as isize);
        let _ = SetPropW(edit, ORIGINAL_PROCEDURE, Some(HANDLE(previous as _)));
    }
}

unsafe extern "system" fn chat_edit(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let enter = wparam.0 == usize::from(VK_RETURN.0);
    if message == WM_KEYDOWN && enter {
        let mut buffer = vec![0u16; 4096];
        let length = unsafe { GetWindowTextW(hwnd, &mut buffer) }.max(0) as usize;
        let text = String::from_utf16_lossy(&buffer[..length]).replace('\r', "\n");
        if let Ok(mut sent) = SENT.lock() {
            sent.push(text);
        }
        unsafe {
            let _ = SetWindowTextW(hwnd, w!(""));
        }
        return LRESULT(0);
    }
    if message == WM_CHAR && wparam.0 == usize::from(b'\r') {
        return LRESULT(0);
    }
    let original = CHAT_PROCEDURE.load(Ordering::SeqCst);
    unsafe {
        CallWindowProcW(
            std::mem::transmute::<isize, WNDPROC>(original),
            hwnd,
            message,
            wparam,
            lparam,
        )
    }
}

pub(crate) fn spawn_chat_window(title: &str, left: i32, top: i32) -> Field {
    spawn_window(
        title,
        left,
        top,
        WS_EX_TOPMOST,
        move |host, instance| unsafe {
            let edit = rich_edit(
                host,
                instance,
                ES_MULTILINE | ES_AUTOVSCROLL,
                (10, 10, 860, 40),
            );
            count_tabs(edit);
            let previous = SetWindowLongPtrW(edit, GWLP_WNDPROC, chat_edit as *const () as isize);
            CHAT_PROCEDURE.store(previous, Ordering::SeqCst);
            edit
        },
    )
}

pub(crate) fn sent_messages() -> Vec<String> {
    SENT.lock().map(|sent| sent.clone()).unwrap_or_default()
}

pub(crate) fn forget_sent_messages() {
    if let Ok(mut sent) = SENT.lock() {
        sent.clear();
    }
}

pub(crate) fn spawn_form_window(title: &str, left: i32, top: i32) -> Field {
    spawn_window(title, left, top, PINNED, |host, instance| unsafe {
        let child = |class: PCWSTR, text: PCWSTR, style: u32, (x, y, width): (i32, i32, i32)| {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                text,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                x,
                y,
                width,
                22,
                Some(host),
                None,
                Some(instance),
                None,
            )
            .unwrap();
        };
        child(w!("STATIC"), w!("Subject"), 0, (10, 8, 80));
        child(
            w!("EDIT"),
            w!("Quarterly numbers"),
            ES_AUTOHSCROLL,
            (95, 8, 300),
        );
        child(w!("STATIC"), w!("Password"), 0, (410, 8, 80));
        child(
            w!("EDIT"),
            w!("hunter2"),
            ES_PASSWORD | ES_AUTOHSCROLL,
            (495, 8, 200),
        );
        child(w!("STATIC"), w!("Message"), 0, (10, 40, 80));
        rich_edit(
            host,
            instance,
            ES_MULTILINE | ES_AUTOVSCROLL,
            (95, 40, 775, 110),
        )
    })
}

pub(crate) fn spawn_thread_window(title: &str, left: i32, top: i32, message: &str) -> Field {
    let message = wide(message);
    spawn_window(title, left, top, PINNED, move |host, instance| unsafe {
        let thread = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("LISTBOX"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER,
            10,
            8,
            860,
            50,
            Some(host),
            None,
            Some(instance),
            None,
        )
        .unwrap();
        SendMessageW(
            thread,
            LB_ADDSTRING,
            None,
            Some(LPARAM(message.as_ptr() as isize)),
        );
        rich_edit(
            host,
            instance,
            ES_MULTILINE | ES_AUTOVSCROLL,
            (10, 66, 860, 90),
        )
    })
}

pub(crate) fn spawn_page_window(title: &str, left: i32, top: i32, lines: &[&str]) -> Field {
    let lines: Vec<Vec<u16>> = lines.iter().map(|line| wide(line)).collect();
    spawn_window(title, left, top, PINNED, move |host, instance| unsafe {
        let mut y = 8;
        for line in &lines {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                PCWSTR(line.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                10,
                y,
                860,
                22,
                Some(host),
                None,
                Some(instance),
                None,
            )
            .unwrap();
            y += 24;
        }
        rich_edit(host, instance, ES_AUTOHSCROLL, (10, y, 400, 24))
    })
}

unsafe fn rich_edit(
    host: HWND,
    instance: HINSTANCE,
    style: u32,
    (x, y, width, height): (i32, i32, i32, i32),
) -> HWND {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("RICHEDIT50W"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
            x,
            y,
            width,
            height,
            Some(host),
            None,
            Some(instance),
            None,
        )
        .unwrap()
    }
}

fn spawn_window(
    title: &str,
    left: i32,
    top: i32,
    ex_style: WINDOW_EX_STYLE,
    build: impl FnOnce(HWND, HINSTANCE) -> HWND + Send + 'static,
) -> Field {
    let (tx, rx) = channel();
    let title = wide(title);
    std::thread::spawn(move || unsafe {
        let _ = LoadLibraryW(w!("Msftedit.dll"));
        let instance = GetModuleHandleW(None).unwrap();
        let class = w!("PithE2EHost");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(host_procedure),
            hInstance: instance.into(),
            lpszClassName: class,
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let host = CreateWindowExW(
            ex_style,
            class,
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            left,
            top,
            900,
            200,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap();
        let edit = build(host, instance.into());
        let _ = ShowWindow(host, SW_SHOWNOACTIVATE);
        tx.send(Field {
            host: host.0 as isize,
            edit: edit.0 as isize,
        })
        .unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    });
    rx.recv().unwrap()
}

unsafe extern "system" fn slow_edit(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_KEYDOWN && wparam.0 == usize::from(VK_V.0) && is_down(VK_CONTROL) {
        if is_down(VK_SHIFT) {
            SHIFTED_PASTES.fetch_add(1, Ordering::SeqCst);
        }
        std::thread::sleep(Duration::from_millis(PASTE_DELAY_MS.load(Ordering::SeqCst)));
    }
    let original = EDIT_PROCEDURE.load(Ordering::SeqCst);
    unsafe {
        CallWindowProcW(
            std::mem::transmute::<isize, WNDPROC>(original),
            hwnd,
            message,
            wparam,
            lparam,
        )
    }
}

pub(crate) fn delay_paste(field: Field, milliseconds: u64) {
    PASTE_DELAY_MS.store(milliseconds, Ordering::SeqCst);
    let edit = HWND(field.edit as _);
    if milliseconds > 0 {
        let previous =
            unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, slow_edit as *const () as isize) };
        EDIT_PROCEDURE.store(previous, Ordering::SeqCst);
    } else {
        let original = EDIT_PROCEDURE.swap(0, Ordering::SeqCst);
        if original != 0 {
            unsafe {
                SetWindowLongPtrW(edit, GWLP_WNDPROC, original);
            }
        }
    }
}

pub(crate) fn set_title(field: Field, title: &str) {
    let title = wide(title);
    unsafe {
        let _ = SetWindowTextW(HWND(field.host as _), PCWSTR(title.as_ptr()));
    }
}
