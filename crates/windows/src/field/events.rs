use std::sync::Mutex;

use pith_core::log;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::field::engage;
use crate::field::reader::Changes;

static TARGET: Mutex<Option<Changes>> = Mutex::new(None);

const EVENTS: [u32; 6] = [
    EVENT_OBJECT_FOCUS,
    EVENT_OBJECT_VALUECHANGE,
    EVENT_OBJECT_TEXTSELECTIONCHANGED,
    EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_CAPTURESTART,
];

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_OBJECT_LOCATIONCHANGE && object != OBJID_CARET.0 {
        return;
    }
    let follows_focus = event == EVENT_OBJECT_FOCUS || event == EVENT_SYSTEM_FOREGROUND;
    if !follows_focus
        && !hwnd.is_invalid()
        && unsafe { GetAncestor(hwnd, GA_ROOT) != GetForegroundWindow() }
    {
        return;
    }
    let woke = !follows_focus
        && !hwnd.is_invalid()
        && if event == EVENT_SYSTEM_CAPTURESTART {
            engage::wake(hwnd, "click")
        } else {
            engage::wake_on_web_event(hwnd)
        };
    if woke {
        return;
    }
    if let Ok(guard) = TARGET.lock()
        && let Some(sender) = guard.as_ref()
    {
        if follows_focus
            || (event == EVENT_SYSTEM_CAPTURESTART && !hwnd.is_invalid() && engage::is_awake(hwnd))
        {
            sender.changed();
        } else if event != EVENT_SYSTEM_CAPTURESTART {
            sender.activity();
        }
    }
}

pub(crate) fn woke() {
    if let Ok(guard) = TARGET.lock()
        && let Some(sender) = guard.as_ref()
    {
        sender.woke();
    }
}

pub struct Hooks(Vec<HWINEVENTHOOK>);

impl Hooks {
    pub fn install(target: Changes) -> Self {
        if let Ok(mut guard) = TARGET.lock() {
            *guard = Some(target);
        }
        let hooks: Vec<HWINEVENTHOOK> = EVENTS
            .iter()
            .filter_map(|event| {
                let hook = unsafe {
                    SetWinEventHook(
                        *event,
                        *event,
                        None,
                        Some(on_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                if hook.is_invalid() {
                    log(&format!(
                        "window event hook {event:#x} not installed: {}",
                        windows::core::Error::from_thread()
                    ));
                    return None;
                }
                Some(hook)
            })
            .collect();
        log(&format!(
            "window event hooks installed: {} of {}",
            hooks.len(),
            EVENTS.len()
        ));
        Self(hooks)
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        if let Ok(mut target) = TARGET.lock() {
            *target = None;
        }
        for hook in &self.0 {
            unsafe {
                let _ = UnhookWinEvent(*hook);
            }
        }
    }
}
