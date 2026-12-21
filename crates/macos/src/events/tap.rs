use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};
use pith_core::log;
use pith_shell::macos::MacLayout;
use pith_shell::{Inbound, Inbox, Stroke, Table};

use super::post::is_marked;

const RETRY: Duration = Duration::from_secs(1);
const WATCH: Duration = Duration::from_secs(3);

pub(super) struct State {
    pub(super) table: Table<MacLayout>,
    swallowed: Mutex<Vec<u32>>,
    inbox: Inbox,
    port: AtomicPtr<CFMachPort>,
}

impl State {
    pub(super) fn leak(inbox: Inbox) -> &'static Self {
        Box::leak(Box::new(Self {
            table: super::table(),
            swallowed: Mutex::default(),
            inbox,
            port: AtomicPtr::new(std::ptr::null_mut()),
        }))
    }

    fn swallow(&self, keycode: u32) {
        let mut swallowed = self
            .swallowed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !swallowed.contains(&keycode) {
            swallowed.push(keycode);
        }
    }

    fn release(&self, keycode: u32) -> bool {
        let mut swallowed = self
            .swallowed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let before = swallowed.len();
        swallowed.retain(|held| *held != keycode);
        swallowed.len() != before
    }

    fn set_enabled(&self, enabled: bool) {
        if let Some(port) = NonNull::new(self.port.load(Ordering::SeqCst)) {
            CGEvent::tap_enable(unsafe { port.as_ref() }, enabled);
        }
    }

    fn is_enabled(&self) -> bool {
        NonNull::new(self.port.load(Ordering::SeqCst))
            .is_some_and(|port| CGEvent::tap_is_enabled(unsafe { port.as_ref() }))
    }
}

unsafe extern "C-unwind" fn callback(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    info: *mut c_void,
) -> *mut CGEvent {
    let state = unsafe { &*info.cast::<State>() };
    let pass = event.as_ptr();
    let event_ref = unsafe { event.as_ref() };
    match kind {
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
            state.set_enabled(true);
            pass
        }
        CGEventType::KeyDown | CGEventType::KeyUp if is_marked(event_ref) => pass,
        CGEventType::KeyDown => {
            let keycode =
                CGEvent::integer_value_field(Some(event_ref), CGEventField::KeyboardEventKeycode)
                    as u32;
            let flags = CGEvent::flags(Some(event_ref)).0 as u32;
            if state.table.resolve(keycode, flags).is_none() {
                return pass;
            }
            state.swallow(keycode);
            state.inbox.post(Inbound::Key(Stroke {
                keycode,
                state: flags,
                time: CGEvent::timestamp(Some(event_ref)) as u32,
            }));
            std::ptr::null_mut()
        }
        CGEventType::KeyUp => {
            let keycode =
                CGEvent::integer_value_field(Some(event_ref), CGEventField::KeyboardEventKeycode)
                    as u32;
            if state.release(keycode) {
                std::ptr::null_mut()
            } else {
                pass
            }
        }
        _ => pass,
    }
}

fn mask() -> u64 {
    [CGEventType::KeyDown, CGEventType::KeyUp]
        .into_iter()
        .fold(0, |all, kind| all | (1 << kind.0))
}

pub(crate) fn can_create() -> bool {
    unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask(),
            Some(callback),
            std::ptr::null_mut(),
        )
    }
    .is_some()
}

fn install(state: &'static State) -> bool {
    let info = std::ptr::from_ref(state).cast_mut().cast::<c_void>();
    let Some(port) = (unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask(),
            Some(callback),
            info,
        )
    }) else {
        return false;
    };
    let Some(source) = CFMachPort::new_run_loop_source(None, Some(&port), 0) else {
        return false;
    };
    let Some(run_loop) = CFRunLoop::current() else {
        return false;
    };
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    let raw = CFRetained::into_raw(port);
    let port = unsafe { raw.as_ref() };
    state.port.store(raw.as_ptr(), Ordering::SeqCst);
    CGEvent::tap_enable(port, true);
    log("key tap installed");
    CFRunLoop::run();
    state.port.store(std::ptr::null_mut(), Ordering::SeqCst);
    port.invalidate();
    false
}

pub(super) fn spawn(state: &'static State) {
    let spawned = std::thread::Builder::new()
        .name("pith-tap".into())
        .spawn(move || {
            while !install(state) {
                std::thread::sleep(RETRY);
            }
        });
    if let Err(error) = spawned {
        log(&format!("key tap thread not started: {error}"));
    }
}

pub(super) fn watch(state: &'static State, trusted: fn() -> bool) {
    let spawned = std::thread::Builder::new()
        .name("pith-tap-watch".into())
        .spawn(move || {
            loop {
                std::thread::sleep(WATCH);
                let allowed = trusted();
                if !allowed && state.is_enabled() {
                    log("accessibility was revoked, key tap disabled");
                    state.set_enabled(false);
                } else if allowed && !state.is_enabled() {
                    state.set_enabled(true);
                }
            }
        });
    if let Err(error) = spawned {
        log(&format!("key tap watch not started: {error}"));
    }
}
