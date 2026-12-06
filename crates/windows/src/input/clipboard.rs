use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_V};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SendMessageW, WM_PASTE};
use windows::core::PCWSTR;

use crate::apps::trims_pasted_space;
use crate::input::keys::{send_typed_then_chord, wait_for_modifiers_released};
use crate::system::process::{process_name, window_pid, window_title};
use crate::system::wide::wide;

const GDI_FORMATS: [u32; 7] = [2, 3, 9, 14, 0x80, 0x82, 0x8E];
const HANDLE_FORMATS: std::ops::RangeInclusive<u32> = 0x200..=0x3FF;
const MODIFIER_WAIT: Duration = Duration::from_secs(2);
const RESTORE_AFTER: Duration = Duration::from_millis(600);
const PRIVACY_FORMATS: [&str; 3] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];

fn open() -> bool {
    for _ in 0..50 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn save() -> Option<Vec<(u32, Vec<u8>)>> {
    let mut saved = Vec::new();
    if !open() {
        return None;
    }
    unsafe {
        let mut format = 0u32;
        loop {
            format = EnumClipboardFormats(format);
            if format == 0 {
                break;
            }
            if GDI_FORMATS.contains(&format) || HANDLE_FORMATS.contains(&format) {
                continue;
            }
            if let Ok(handle) = GetClipboardData(format) {
                let global = HGLOBAL(handle.0);
                let pointer = GlobalLock(global);
                if pointer.is_null() {
                    continue;
                }
                let size = GlobalSize(global);
                if size > 0 {
                    saved.push((
                        format,
                        std::slice::from_raw_parts(pointer as *const u8, size).to_vec(),
                    ));
                }
                let _ = GlobalUnlock(global);
            }
        }
        let _ = CloseClipboard();
    }
    Some(saved)
}

fn put(format: u32, data: &[u8]) {
    unsafe {
        let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)) else {
            return;
        };
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            let _ = GlobalFree(Some(global));
            return;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), pointer as *mut u8, data.len());
        let _ = GlobalUnlock(global);
        if SetClipboardData(format, Some(HANDLE(global.0))).is_err() {
            let _ = GlobalFree(Some(global));
        }
    }
}

fn register(name: &str) -> u32 {
    let name = wide(name);
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
}

fn set_text(text: &str) -> bool {
    if !open() {
        return false;
    }
    unsafe {
        let _ = EmptyClipboard();
        let bytes: Vec<u8> = text
            .encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        put(CF_UNICODETEXT.0 as u32, &bytes);
        for name in PRIVACY_FORMATS {
            put(register(name), &[0, 0, 0, 0]);
        }
        let _ = CloseClipboard();
    }
    true
}

pub fn copy(text: &str) -> bool {
    set_text(text)
}

fn restore(saved: &[(u32, Vec<u8>)]) {
    if !open() {
        return;
    }
    unsafe {
        let _ = EmptyClipboard();
        for (format, data) in saved {
            put(*format, data);
        }
        let _ = CloseClipboard();
    }
}

fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

#[derive(Clone, Copy)]
pub enum Trigger {
    Chord,
    Message(isize),
}

impl Trigger {
    fn ready(self) -> bool {
        match self {
            Trigger::Chord => wait_for_modifiers_released(MODIFIER_WAIT),
            Trigger::Message(_) => true,
        }
    }

    fn split(self, text: &str) -> (&str, &str) {
        match self {
            Trigger::Chord if foreground_trims_pasted_space() => split_leading_spaces(text),
            Trigger::Chord | Trigger::Message(_) => ("", text),
        }
    }

    fn fire(self, typed: &str) {
        match self {
            Trigger::Chord => send_typed_then_chord(typed, &[VK_CONTROL], VK_V),
            Trigger::Message(hwnd) => unsafe {
                SendMessageW(HWND(hwnd as _), WM_PASTE, None, None);
            },
        }
    }
}

fn foreground_trims_pasted_space() -> bool {
    let window = unsafe { GetForegroundWindow() };
    window_pid(window)
        .and_then(process_name)
        .is_some_and(|app| trims_pasted_space(&app, &window_title(window)))
}

fn split_leading_spaces(text: &str) -> (&str, &str) {
    let rest = text.trim_start_matches(' ');
    text.split_at(text.len() - rest.len())
}

type Dropped = Box<dyn Fn() + Send>;

struct Job {
    trigger: Trigger,
    text: String,
    dropped: Option<Dropped>,
}

impl Job {
    fn abandon(self) {
        if let Some(dropped) = self.dropped {
            dropped();
        }
    }
}

fn abandon_all(first: Job, queue: &Receiver<Job>) {
    first.abandon();
    while let Ok(job) = queue.try_recv() {
        job.abandon();
    }
}

fn paste_burst(first: Job, queue: &Receiver<Job>) {
    let Some(saved) = save() else {
        return abandon_all(first, queue);
    };
    let mut ours = None;
    let mut next = Some(first);
    while let Some(job) = next {
        let untouched = ours.is_none_or(|seq| seq == sequence());
        let (typed, pasted) = job.trigger.split(&job.text);
        if !untouched || !job.trigger.ready() || !set_text(pasted) {
            abandon_all(job, queue);
            break;
        }
        ours = Some(sequence());
        job.trigger.fire(typed);
        next = queue.recv_timeout(RESTORE_AFTER).ok();
    }
    if ours.is_some_and(|seq| seq == sequence()) {
        restore(&saved);
    }
}

fn enqueue(job: Job) {
    static QUEUE: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (sender, receiver) = channel::<Job>();
        std::thread::spawn(move || {
            while let Ok(job) = receiver.recv() {
                paste_burst(job, &receiver);
            }
        });
        Mutex::new(sender)
    });
    match queue.lock() {
        Ok(sender) => {
            if let Err(error) = sender.send(job) {
                error.0.abandon();
            }
        }
        Err(_) => job.abandon(),
    }
}

pub fn paste(text: String, trigger: Trigger) {
    enqueue(Job {
        trigger,
        text,
        dropped: None,
    });
}

pub fn paste_reporting(text: String, trigger: Trigger, dropped: impl Fn() + Send + 'static) {
    enqueue(Job {
        trigger,
        text,
        dropped: Some(Box::new(dropped)),
    });
}
