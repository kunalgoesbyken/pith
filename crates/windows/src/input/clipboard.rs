use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use pith_core::{SECONDS_PER_HOUR, log};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteEnhMetaFile, GetEnhMetaFileBits, HENHMETAFILE, SetEnhMetaFileBits,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, GetOpenClipboardWindow, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{
    CF_BITMAP, CF_DSPBITMAP, CF_DSPENHMETAFILE, CF_DSPMETAFILEPICT, CF_ENHMETAFILE,
    CF_METAFILEPICT, CF_PALETTE, CF_UNICODETEXT, CLIPBOARD_FORMAT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_V};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetShellWindow, MSG,
    MsgWaitForMultipleObjects, PM_QS_SENDMESSAGE, PM_REMOVE, PeekMessageW, PostMessageW,
    QS_ALLINPUT, QS_SENDMESSAGE, SendMessageW, WINDOW_EX_STYLE, WM_APP, WM_CHAR,
    WM_DESTROYCLIPBOARD, WM_PASTE, WM_RENDERFORMAT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::apps::trims_pasted_space;
use crate::field::caret::gui_thread_info;
use crate::host::process::{descends_from, process_name, window_pid, window_title};
use crate::host::wide::wide;
use crate::input::hold::{self, Token};
use crate::input::keys::{
    let_go_of_released_modifiers, modifiers_released, send_typed_then_chord, type_text,
};
use crate::ui;

const MODIFIER_WAIT: Duration = Duration::from_secs(2);
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const RESTORE_SETTLE: Duration = Duration::from_millis(300);
const POLL: Duration = Duration::from_millis(5);
const IDLE: Duration = Duration::from_secs(SECONDS_PER_HOUR);
const OPEN_TRIES: u32 = 100;
const SAVE_BUDGET: usize = 64 << 20;
const SAVE_TIME: Duration = Duration::from_secs(1);
const HANDLE_FORMATS: std::ops::RangeInclusive<u32> = 0x200..=0x3FF;
const WAKE: u32 = WM_APP;
#[cfg(feature = "testing")]
static REFUSE_NEXT_OFFER: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);
static WORKER: OnceLock<Worker> = OnceLock::new();
static TURN: Mutex<()> = Mutex::new(());
const OWNER_CLASS: PCWSTR = w!("PithPasteOwner");
const PRIVACY_FORMATS: [&str; 3] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];

fn id(format: CLIPBOARD_FORMAT) -> u32 {
    u32::from(format.0)
}

fn rebuilt_by_system() -> [u32; 6] {
    [
        id(CF_BITMAP),
        id(CF_METAFILEPICT),
        id(CF_PALETTE),
        id(CF_DSPBITMAP),
        id(CF_DSPMETAFILEPICT),
        id(CF_DSPENHMETAFILE),
    ]
}

#[derive(Default)]
struct Offer {
    window: Cell<isize>,
    bytes: RefCell<Vec<u8>>,
    armed: Cell<bool>,
    target: Cell<Option<u32>>,
    rendered: Cell<bool>,
    lost: Cell<bool>,
    emptying: Cell<bool>,
}

thread_local! {
    static OFFER: Offer = Offer::default();
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_RENDERFORMAT => {
            OFFER.with(|offer| {
                put(wparam.0 as u32, &offer.bytes.borrow());
                if offer.armed.get() && asked_by(offer.target.get()) {
                    offer.rendered.set(true);
                }
            });
            LRESULT(0)
        }
        WM_DESTROYCLIPBOARD => {
            OFFER.with(|offer| {
                if !offer.emptying.get() {
                    offer.lost.set(true);
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn asked_by(target: Option<u32>) -> bool {
    let asker = unsafe { GetOpenClipboardWindow() }
        .ok()
        .and_then(window_pid);
    asker.is_none_or(|pid| target.is_none_or(|wanted| wanted == pid || works_for(pid, wanted)))
}

fn works_for(asker: u32, target: u32) -> bool {
    let shell = window_pid(unsafe { GetShellWindow() });
    shell != Some(target) && descends_from(asker, target)
}

fn serve_sent_messages(limit: Duration) {
    unsafe {
        MsgWaitForMultipleObjects(None, false, limit.as_millis() as u32, QS_SENDMESSAGE);
        let mut message = MSG::default();
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_REMOVE | PM_QS_SENDMESSAGE);
    }
}

pub struct Opened {
    _turn: MutexGuard<'static, ()>,
}

impl Opened {
    pub fn once(owner: Option<HWND>) -> Option<Self> {
        let turn = TURN.try_lock().ok()?;
        unsafe { OpenClipboard(owner) }.ok()?;
        Some(Self { _turn: turn })
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn open(owner: Option<HWND>) -> Option<Opened> {
    for _ in 0..OPEN_TRIES {
        if let Some(opened) = Opened::once(owner) {
            return Some(opened);
        }
        serve_sent_messages(POLL);
    }
    None
}

fn ours() -> bool {
    let window = OFFER.with(|offer| offer.window.get());
    unsafe { GetClipboardOwner() }.is_ok_and(|owner| owner.0 as isize == window)
}

fn empty() {
    OFFER.with(|offer| offer.emptying.set(true));
    unsafe {
        let _ = EmptyClipboard();
    }
    OFFER.with(|offer| offer.emptying.set(false));
}

enum Piece {
    Bytes(u32, Vec<u8>),
    Metafile(Vec<u8>),
}

impl Piece {
    fn len(&self) -> usize {
        match self {
            Piece::Bytes(_, data) | Piece::Metafile(data) => data.len(),
        }
    }
}

enum Read {
    Piece(Piece),
    Nothing,
    Unsaveable,
}

fn read_metafile(handle: HANDLE, room: usize) -> Read {
    let metafile = HENHMETAFILE(handle.0);
    unsafe {
        let size = GetEnhMetaFileBits(metafile, None) as usize;
        if size == 0 || size > room {
            return Read::Unsaveable;
        }
        let mut data = vec![0u8; size];
        if GetEnhMetaFileBits(metafile, Some(&mut data)) as usize == size {
            Read::Piece(Piece::Metafile(data))
        } else {
            Read::Unsaveable
        }
    }
}

fn read_bytes(format: u32, handle: HANDLE, room: usize) -> Read {
    let global = HGLOBAL(handle.0);
    unsafe {
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            return Read::Unsaveable;
        }
        let size = GlobalSize(global);
        let read = match size {
            0 => Read::Nothing,
            size if size > room => Read::Unsaveable,
            size => Read::Piece(Piece::Bytes(
                format,
                std::slice::from_raw_parts(pointer as *const u8, size).to_vec(),
            )),
        };
        let _ = GlobalUnlock(global);
        read
    }
}

fn read(format: u32, room: usize) -> Read {
    if HANDLE_FORMATS.contains(&format) {
        return Read::Unsaveable;
    }
    let Ok(handle) = (unsafe { GetClipboardData(format) }) else {
        return Read::Unsaveable;
    };
    if format == id(CF_ENHMETAFILE) {
        read_metafile(handle, room)
    } else {
        read_bytes(format, handle, room)
    }
}

fn read_all() -> Option<Vec<Piece>> {
    let skipped = rebuilt_by_system();
    let started = Instant::now();
    let mut pieces = Vec::new();
    let mut seen = 0;
    let mut room = SAVE_BUDGET;
    let mut format = 0;
    loop {
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        if skipped.contains(&format) {
            continue;
        }
        if started.elapsed() > SAVE_TIME {
            return None;
        }
        seen += 1;
        match read(format, room) {
            Read::Piece(piece) => {
                room -= piece.len();
                pieces.push(piece);
            }
            Read::Nothing => {}
            Read::Unsaveable => return None,
        }
    }
    (seen == 0 || !pieces.is_empty()).then_some(pieces)
}

fn save() -> Option<(Vec<Piece>, u32)> {
    let _opened = open(None)?;
    read_all().map(|pieces| (pieces, unsafe { GetClipboardSequenceNumber() }))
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

fn put_piece(piece: &Piece) {
    match piece {
        Piece::Bytes(format, data) => put(*format, data),
        Piece::Metafile(data) => unsafe {
            let metafile = SetEnhMetaFileBits(data);
            if !metafile.is_invalid()
                && SetClipboardData(id(CF_ENHMETAFILE), Some(HANDLE(metafile.0))).is_err()
            {
                let _ = DeleteEnhMetaFile(Some(metafile));
            }
        },
    }
}

fn register(name: &str) -> u32 {
    let name = wide(name);
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
}

fn mark_private() {
    for name in PRIVACY_FORMATS {
        put(register(name), &[0, 0, 0, 0]);
    }
}

fn unicode_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(feature = "testing")]
#[doc(hidden)]
pub fn fail_next_offer() {
    REFUSE_NEXT_OFFER.store(true, Ordering::SeqCst);
}

#[cfg(feature = "testing")]
fn offer_refused() -> bool {
    REFUSE_NEXT_OFFER.swap(false, Ordering::SeqCst)
}

#[cfg(not(feature = "testing"))]
fn offer_refused() -> bool {
    false
}

pub fn copy(text: &str) -> bool {
    let Some(_opened) = open(None) else {
        return false;
    };
    unsafe {
        let _ = EmptyClipboard();
    }
    put(id(CF_UNICODETEXT), &unicode_bytes(text));
    mark_private();
    true
}

enum Basis {
    Sequence(u32),
    Ownership,
}

impl Basis {
    fn holds(&self) -> bool {
        match self {
            Basis::Sequence(sequence) => *sequence == unsafe { GetClipboardSequenceNumber() },
            Basis::Ownership => ours(),
        }
    }
}

fn offer(text: &str, basis: Basis) -> bool {
    let window = OFFER.with(|offer| {
        *offer.bytes.borrow_mut() = unicode_bytes(text);
        offer.armed.set(false);
        offer.rendered.set(false);
        offer.lost.set(false);
        HWND(offer.window.get() as _)
    });
    let Some(_opened) = open(Some(window)) else {
        return false;
    };
    if !basis.holds() {
        return false;
    }
    empty();
    if !offer_refused() {
        unsafe {
            let _ = SetClipboardData(id(CF_UNICODETEXT), None);
        }
    }
    mark_private();
    unsafe { IsClipboardFormatAvailable(id(CF_UNICODETEXT)) }.is_ok()
}

fn restore(saved: &[Piece]) {
    let Some(_opened) = open(None) else {
        log("could not give the clipboard back");
        return;
    };
    if !ours() {
        return;
    }
    empty();
    for piece in saved {
        put_piece(piece);
    }
}

fn rendered() -> bool {
    OFFER.with(|offer| offer.rendered.get())
}

fn lost() -> bool {
    OFFER.with(|offer| offer.lost.get())
}

fn pump(limit: Duration, poll: Duration, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        let wait = left.min(poll).as_millis() as u32;
        unsafe {
            MsgWaitForMultipleObjects(None, false, wait, QS_ALLINPUT);
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Trigger {
    Chord,
    Message(isize),
}

impl Trigger {
    fn ready(self) -> bool {
        match self {
            Trigger::Chord => {
                let mut free = false;
                pump(MODIFIER_WAIT, POLL, || {
                    free = modifiers_released();
                    free
                });
                if free {
                    let_go_of_released_modifiers();
                }
                free
            }
            Trigger::Message(_) => true,
        }
    }

    fn type_text(self, text: &str) -> bool {
        match self {
            Trigger::Chord => type_text(text),
            Trigger::Message(hwnd) => {
                for unit in text.encode_utf16() {
                    unsafe {
                        SendMessageW(HWND(hwnd as _), WM_CHAR, Some(WPARAM(unit as usize)), None);
                    }
                }
                true
            }
        }
    }

    fn split(self, text: &str) -> (&str, &str) {
        match self {
            Trigger::Chord if foreground_trims_pasted_space() => split_leading_spaces(text),
            Trigger::Chord | Trigger::Message(_) => ("", text),
        }
    }

    fn fire(self, typed: &str) -> bool {
        match self {
            Trigger::Chord => send_typed_then_chord(typed, &[VK_CONTROL], VK_V),
            Trigger::Message(hwnd) => {
                unsafe {
                    SendMessageW(HWND(hwnd as _), WM_PASTE, None, None);
                }
                true
            }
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

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    window: isize,
    focus: isize,
}

impl Target {
    fn current() -> Self {
        let window = unsafe { GetForegroundWindow() };
        let focus = gui_thread_info(Some(window)).map_or(HWND::default(), |info| info.hwndFocus);
        Self {
            window: window.0 as isize,
            focus: focus.0 as isize,
        }
    }
}

type Dropped = Box<dyn Fn() + Send>;

struct Job {
    trigger: Trigger,
    text: String,
    target: Option<Target>,
    dropped: Option<Dropped>,
    hold: Option<Token>,
}

impl Job {
    fn new(text: String, trigger: Trigger, dropped: Option<Dropped>) -> Self {
        let target = match trigger {
            Trigger::Chord => Some(Target::current()),
            Trigger::Message(_) => None,
        };
        Self {
            trigger,
            text,
            target,
            dropped,
            hold: hold::current(),
        }
    }

    fn keys_slipped(&self) -> bool {
        self.hold.is_some() && hold::lost()
    }

    fn target_pid(&self) -> Option<u32> {
        match self.trigger {
            Trigger::Chord => self
                .target
                .and_then(|target| window_pid(HWND(target.window as _))),
            Trigger::Message(hwnd) => window_pid(HWND(hwnd as _)),
        }
    }

    fn aimed_at_the_same_place(&self) -> bool {
        self.target.is_none_or(|target| target == Target::current())
    }

    fn abandon(self) {
        if let Some(dropped) = self.dropped {
            dropped();
        }
    }
}

type Queue = Arc<Mutex<VecDeque<Job>>>;

fn next_job(queue: &Queue) -> Option<Job> {
    queue.lock().ok()?.pop_front()
}

fn has_job(queue: &Queue) -> bool {
    queue.lock().is_ok_and(|jobs| !jobs.is_empty())
}

fn abandon_all(first: Job, queue: &Queue) {
    first.abandon();
    while let Some(job) = next_job(queue) {
        job.abandon();
    }
}

enum Delivery {
    Pasted,
    Typed,
    Dropped,
}

fn type_instead(job: &Job) -> Delivery {
    if job.text.contains(char::is_control) {
        log("could not save the clipboard, and typing a line break could send the message");
        return Delivery::Dropped;
    }
    log("could not save the clipboard, typing the text instead");
    if !job.aimed_at_the_same_place() || job.keys_slipped() {
        return Delivery::Dropped;
    }
    hold::text_selected(false);
    if job.trigger.type_text(&job.text) {
        Delivery::Typed
    } else {
        Delivery::Dropped
    }
}

fn deliver(job: &Job, held: &mut Option<Vec<Piece>>) -> Delivery {
    let (typed, pasted) = job.trigger.split(&job.text);
    if !job.trigger.ready() || !job.aimed_at_the_same_place() || job.keys_slipped() {
        return Delivery::Dropped;
    }
    if lost() {
        *held = None;
    }
    let basis = if held.is_some() {
        Basis::Ownership
    } else {
        let Some((pieces, sequence)) = save() else {
            return type_instead(job);
        };
        *held = Some(pieces);
        Basis::Sequence(sequence)
    };
    if !offer(pasted, basis) || !job.aimed_at_the_same_place() || job.keys_slipped() {
        return Delivery::Dropped;
    }
    hold::text_selected(false);
    OFFER.with(|offer| {
        offer.target.set(job.target_pid());
        offer.armed.set(true);
    });
    if job.trigger.fire(typed) {
        Delivery::Pasted
    } else {
        Delivery::Dropped
    }
}

fn burst(first: Job, queue: &Queue) {
    let mut held: Option<Vec<Piece>> = None;
    let mut next = Some(first);
    while let Some(mut job) = next {
        match deliver(&job, &mut held) {
            Delivery::Dropped => {
                abandon_all(job, queue);
                break;
            }
            Delivery::Pasted => {
                pump(READ_TIMEOUT, POLL, || rendered() || lost());
                job.hold = None;
                pump(RESTORE_SETTLE, POLL, || has_job(queue));
            }
            Delivery::Typed => job.hold = None,
        }
        next = next_job(queue);
    }
    if let Some(saved) = held {
        restore(&saved);
    }
}

fn create_window() -> Option<HWND> {
    let instance = ui::instance().ok()?;
    ui::register_class(&ui::window_class(Some(procedure), instance, OWNER_CLASS));
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            OWNER_CLASS,
            w!("pith-paste"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
    .ok()
}

fn serve(queue: Queue, window: Sender<isize>) {
    let Some(owner) = create_window() else {
        let _ = window.send(0);
        return;
    };
    OFFER.with(|offer| offer.window.set(owner.0 as isize));
    let _ = window.send(owner.0 as isize);
    loop {
        pump(IDLE, IDLE, || has_job(&queue));
        loop {
            RUNNING.store(true, Ordering::SeqCst);
            let Some(job) = next_job(&queue) else {
                RUNNING.store(false, Ordering::SeqCst);
                break;
            };
            burst(job, &queue);
        }
    }
}

struct Worker {
    queue: Queue,
    window: isize,
}

fn worker() -> &'static Worker {
    WORKER.get_or_init(|| {
        let queue = Queue::default();
        let (sender, receiver) = channel();
        let shared = queue.clone();
        std::thread::spawn(move || serve(shared, sender));
        Worker {
            queue,
            window: receiver.recv().unwrap_or(0),
        }
    })
}

fn enqueue(job: Job) {
    let worker = worker();
    if worker.window == 0 {
        return job.abandon();
    }
    let Ok(mut jobs) = worker.queue.lock() else {
        return job.abandon();
    };
    jobs.push_back(job);
    drop(jobs);
    unsafe {
        let _ = PostMessageW(Some(HWND(worker.window as _)), WAKE, WPARAM(0), LPARAM(0));
    }
}

pub fn finish(limit: Duration) {
    let Some(worker) = WORKER.get() else {
        return;
    };
    let deadline = Instant::now() + limit;
    while (RUNNING.load(Ordering::SeqCst) || has_job(&worker.queue)) && Instant::now() < deadline {
        std::thread::sleep(POLL);
    }
}

pub fn paste(text: String, trigger: Trigger) {
    enqueue(Job::new(text, trigger, None));
}

pub fn paste_reporting(text: String, trigger: Trigger, dropped: impl Fn() + Send + 'static) {
    enqueue(Job::new(text, trigger, Some(Box::new(dropped))));
}
