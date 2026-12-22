use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use pith_core::log_once;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_PACKET, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED,
    LLKHF_UP, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostThreadMessageW,
    QS_ALLINPUT, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP,
};

use super::keys::deselect;

pub const MARK: usize = 0x5049_5448;

const HOLD_LIMIT: Duration = Duration::from_millis(1000);
const INSTALL_WAIT: Duration = Duration::from_millis(100);
const START_WAIT: Duration = Duration::from_secs(2);
const QUEUE_CAP: usize = 1024;
const DRAIN_ROUNDS: usize = 8;
const SHIFT: u8 = 1;
const CONTROL: u8 = 2;
const ALT: u8 = 4;
const WIN: u8 = 8;
const NO_TIMEOUT: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Held {
    vk: u16,
    scan: u16,
    extended: bool,
    up: bool,
    window: isize,
}

struct State {
    swallowing: bool,
    deadline: Option<Instant>,
    events: Vec<Held>,
}

enum Command {
    Begin(Sender<()>),
    End,
}

struct Worker {
    commands: Sender<Command>,
    thread: u32,
}

static STATE: Mutex<State> = Mutex::new(State {
    swallowing: false,
    deadline: None,
    events: Vec::new(),
});
static TOKENS: AtomicUsize = AtomicUsize::new(0);
static RELEASED: AtomicU8 = AtomicU8::new(0);
static LOST: AtomicBool = AtomicBool::new(false);
static SELECTED: AtomicBool = AtomicBool::new(false);
static WORKER: OnceLock<Option<Worker>> = OnceLock::new();

fn modifier_bit(vk: u16) -> Option<u8> {
    let vk = VIRTUAL_KEY(vk);
    [
        (SHIFT, &[VK_SHIFT, VK_LSHIFT, VK_RSHIFT][..]),
        (CONTROL, &[VK_CONTROL, VK_LCONTROL, VK_RCONTROL][..]),
        (ALT, &[VK_MENU, VK_LMENU, VK_RMENU][..]),
        (WIN, &[VK_LWIN, VK_RWIN][..]),
    ]
    .into_iter()
    .find_map(|(bit, keys)| keys.contains(&vk).then_some(bit))
}

pub fn released(vk: VIRTUAL_KEY) -> bool {
    modifier_bit(vk.0).is_some_and(|bit| RELEASED.load(Ordering::SeqCst) & bit != 0)
}

pub fn lost() -> bool {
    LOST.load(Ordering::SeqCst)
}

pub fn text_selected(selected: bool) {
    SELECTED.store(selected, Ordering::SeqCst);
}

fn foreground() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

fn swallow(info: &KBDLLHOOKSTRUCT) -> bool {
    let Ok(mut state) = STATE.try_lock() else {
        return false;
    };
    let open = state
        .deadline
        .is_some_and(|deadline| Instant::now() < deadline);
    if !state.swallowing || !open || state.events.len() >= QUEUE_CAP {
        return false;
    }
    let up = info.flags.0 & LLKHF_UP.0 != 0;
    let vk = info.vkCode as u16;
    if let Some(bit) = modifier_bit(vk) {
        if up {
            RELEASED.fetch_or(bit, Ordering::SeqCst);
        } else {
            RELEASED.fetch_and(!bit, Ordering::SeqCst);
        }
    }
    state.events.push(Held {
        vk,
        scan: info.scanCode as u16,
        extended: info.flags.0 & LLKHF_EXTENDED.0 != 0,
        up,
        window: foreground(),
    });
    true
}

unsafe extern "system" fn procedure(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let info = unsafe { (lparam.0 as *const KBDLLHOOKSTRUCT).as_ref() };
    if code >= 0 && info.is_some_and(|info| info.dwExtraInfo != MARK && swallow(info)) {
        return LRESULT(1);
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn input_of(held: &Held) -> INPUT {
    let up = if held.up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let ki = if held.vk == VK_PACKET.0 {
        KEYBDINPUT {
            wVk: VIRTUAL_KEY(0),
            wScan: held.scan,
            dwFlags: KEYEVENTF_UNICODE | up,
            time: 0,
            dwExtraInfo: MARK,
        }
    } else {
        let extended = if held.extended {
            KEYEVENTF_EXTENDEDKEY
        } else {
            KEYBD_EVENT_FLAGS(0)
        };
        KEYBDINPUT {
            wVk: VIRTUAL_KEY(held.vk),
            wScan: held.scan,
            dwFlags: extended | up,
            time: 0,
            dwExtraInfo: MARK,
        }
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

fn replay(events: &[Held]) {
    let window = foreground();
    let inputs: Vec<INPUT> = events
        .iter()
        .filter(|held| held.up || held.window == window || modifier_bit(held.vk).is_some())
        .map(input_of)
        .collect();
    if inputs.is_empty() {
        return;
    }
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        log_once("could not give back every key that was held for a moment");
    }
}

fn take_events() -> Vec<Held> {
    STATE
        .lock()
        .map(|mut state| std::mem::take(&mut state.events))
        .unwrap_or_default()
}

fn finish(hook: &mut Option<HHOOK>, expired: bool) {
    let Some(hook) = hook.take() else {
        return;
    };
    for _ in 0..DRAIN_ROUNDS {
        let batch = take_events();
        if batch.is_empty() {
            break;
        }
        if expired {
            LOST.store(true, Ordering::SeqCst);
        }
        if batch[0].window == foreground() && SELECTED.swap(false, Ordering::SeqCst) {
            deselect();
        }
        replay(&batch);
    }
    if let Ok(mut state) = STATE.lock() {
        state.swallowing = false;
    }
    replay(&take_events());
    unsafe {
        let _ = UnhookWindowsHookEx(hook);
    }
}

fn install(hook: &mut Option<HHOOK>) {
    if hook.is_some() {
        return;
    }
    let instance = unsafe { GetModuleHandleW(None) }
        .ok()
        .map(|module| module.into());
    match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(procedure), instance, 0) } {
        Ok(installed) => {
            if let Ok(mut state) = STATE.lock() {
                state.events.clear();
                state.deadline = Some(Instant::now() + HOLD_LIMIT);
                state.swallowing = true;
            }
            RELEASED.store(0, Ordering::SeqCst);
            LOST.store(false, Ordering::SeqCst);
            text_selected(false);
            *hook = Some(installed);
        }
        Err(error) => log_once(&format!("could not hold keys for a moment: {error}")),
    }
}

fn deadline() -> Option<Instant> {
    STATE
        .lock()
        .ok()
        .filter(|state| state.swallowing)
        .and_then(|state| state.deadline)
}

fn pump_messages() {
    let mut message = MSG::default();
    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
        unsafe {
            DispatchMessageW(&message);
        }
    }
}

fn serve(commands: Receiver<Command>, started: Sender<u32>) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    }
    pump_messages();
    let _ = started.send(unsafe { GetCurrentThreadId() });
    let mut hook: Option<HHOOK> = None;
    let mut waiting = VecDeque::new();
    loop {
        let wait = match (hook.is_some(), deadline()) {
            (true, Some(due)) => due
                .saturating_duration_since(Instant::now())
                .as_millis()
                .min(u128::from(NO_TIMEOUT - 1)) as u32,
            _ => NO_TIMEOUT,
        };
        unsafe {
            MsgWaitForMultipleObjects(Some(&[]), false, wait, QS_ALLINPUT);
        }
        pump_messages();
        waiting.extend(commands.try_iter());
        if hook.is_some() && deadline().is_none_or(|due| Instant::now() >= due) {
            finish(&mut hook, true);
        }
        while let Some(command) = waiting.pop_front() {
            match command {
                Command::Begin(ready) => {
                    install(&mut hook);
                    let _ = ready.send(());
                }
                Command::End => finish(&mut hook, false),
            }
        }
    }
}

fn worker() -> Option<&'static Worker> {
    WORKER
        .get_or_init(|| {
            let (commands, received) = channel();
            let (started, ready) = channel();
            std::thread::Builder::new()
                .name("pith-hold".into())
                .spawn(move || serve(received, started))
                .ok()?;
            let thread = ready.recv_timeout(START_WAIT).ok()?;
            Some(Worker { commands, thread })
        })
        .as_ref()
}

fn send(command: Command) {
    let Some(worker) = worker() else {
        return;
    };
    if worker.commands.send(command).is_ok() {
        unsafe {
            let _ = PostThreadMessageW(worker.thread, WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}

pub struct Token(());

pub fn begin() -> Token {
    TOKENS.fetch_add(1, Ordering::SeqCst);
    let (ready, installed) = channel();
    send(Command::Begin(ready));
    let _ = installed.recv_timeout(INSTALL_WAIT);
    Token(())
}

pub fn current() -> Option<Token> {
    TOKENS
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |held| {
            (held > 0).then_some(held + 1)
        })
        .ok()
        .map(|_| Token(()))
}

impl Clone for Token {
    fn clone(&self) -> Self {
        TOKENS.fetch_add(1, Ordering::SeqCst);
        Token(())
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        if TOKENS.fetch_sub(1, Ordering::SeqCst) == 1 {
            send(Command::End);
        }
    }
}
