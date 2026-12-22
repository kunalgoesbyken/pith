use std::cell::RefCell;

use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::NSImage;
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSSize, NSString};
use pith_core::{Look, ORANGE, PAUSED_GREY, TrayCommand, argb, log, render_mark};
use pith_shell::macos::APPS;
use pith_shell::{Host, Inbound, Inbox, Item, LaunchAgent, Shown, TrayPanel, items};

use crate::bitmap::picture;
use crate::host::{MacosHost, translocated};
use crate::main_thread::later;

const ICON_PIXELS: u32 = 36;
const ICON_POINTS: f64 = 18.0;
const OPAQUE: u32 = 255;
const TRANSLOCATED: &str = "Pith is running from a temporary location because it was opened straight from Downloads. Move Pith.app to Applications, open it from there, then turn on Start at login.";

enum Pick {
    Command(TrayCommand),
    StartAtLogin,
}

struct Ivars {
    picks: RefCell<Vec<Pick>>,
    inbox: Inbox,
    agent: Option<LaunchAgent>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PithMenuTarget"]
    #[ivars = Ivars]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(pick:))]
        fn pick(&self, sender: &AnyObject) {
            let tag: isize = unsafe { msg_send![sender, tag] };
            let ivars = self.ivars();
            let picks = ivars.picks.borrow();
            match usize::try_from(tag).ok().and_then(|index| picks.get(index)) {
                Some(Pick::Command(command)) => {
                    ivars.inbox.post(Inbound::Command(command.clone()));
                }
                Some(Pick::StartAtLogin) => {
                    if let Some(agent) = &ivars.agent {
                        let enable = !agent.enabled();
                        if enable && translocated() {
                            log(TRANSLOCATED);
                            MacosHost.notify(TRANSLOCATED.to_string());
                        } else if let Err(error) = agent.set(enable) {
                            log(&format!("start at login not changed: {error}"));
                        }
                    }
                    drop(picks);
                    refresh_last();
                }
                None => {}
            }
        }
    }
);

struct Bar {
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    target: Retained<Target>,
    last: Shown,
}

thread_local! {
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
}

fn icon(active: bool) -> Option<Retained<NSImage>> {
    let look = Look::single(if active { ORANGE } else { PAUSED_GREY });
    let rgba = render_mark(ICON_PIXELS, &look);
    let pixels: Vec<u32> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[red, green, blue, alpha]| {
            let alpha = u32::from(*alpha);
            let lit = |channel: u8| u32::from(channel) * alpha / OPAQUE;
            argb(alpha, [lit(*red), lit(*green), lit(*blue)])
        })
        .collect();
    let picture = picture(ICON_PIXELS as usize, ICON_PIXELS as usize, &pixels)?;
    Some(NSImage::initWithCGImage_size(
        NSImage::alloc(),
        &picture,
        NSSize {
            width: ICON_POINTS,
            height: ICON_POINTS,
        },
    ))
}

fn entry(
    marker: MainThreadMarker,
    target: &Target,
    index: usize,
    label: &str,
    enabled: bool,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(marker),
            &NSString::from_str(label),
            Some(sel!(pick:)),
            &NSString::from_str(""),
        )
    };
    unsafe {
        item.setTarget(Some(target));
    }
    item.setTag(index as isize);
    item.setEnabled(enabled);
    item
}

fn rebuild(marker: MainThreadMarker, bar: &mut Bar, shown: Shown) {
    let agent = bar.target.ivars().agent.clone();
    let start = agent.as_ref().map(LaunchAgent::enabled);
    let mut picks = Vec::new();
    bar.menu.removeAllItems();
    for line in items(&shown, &APPS, start) {
        let index = picks.len();
        let item = match line {
            Item::Separator => {
                bar.menu.addItem(&NSMenuItem::separatorItem(marker));
                continue;
            }
            Item::Info(text) => entry(marker, &bar.target, index, &text, false),
            Item::Command {
                label,
                enabled,
                command,
            } => {
                picks.push(Pick::Command(command));
                entry(marker, &bar.target, index, &label, enabled)
            }
            Item::StartAtLogin(checked) => {
                picks.push(Pick::StartAtLogin);
                let item = entry(marker, &bar.target, index, "Start at login", true);
                item.setState(if checked {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                item
            }
        };
        bar.menu.addItem(&item);
    }
    *bar.target.ivars().picks.borrow_mut() = picks;
    if let Some(button) = bar.item.button(marker) {
        button.setImage(icon(shown.view.active).as_deref());
        button.setToolTip(Some(&NSString::from_str(&shown.view.status)));
    }
    bar.last = shown;
}

fn refresh_last() {
    later(|marker| {
        BAR.with(|cell| {
            if let Some(bar) = cell.borrow_mut().as_mut() {
                let shown = bar.last.clone();
                rebuild(marker, bar, shown);
            }
        });
    });
}

pub(crate) fn install(marker: MainThreadMarker, inbox: Inbox, agent: Option<LaunchAgent>) {
    let target = marker.alloc::<Target>().set_ivars(Ivars {
        picks: RefCell::new(Vec::new()),
        inbox,
        agent,
    });
    let target: Retained<Target> = unsafe { msg_send![super(target), init] };
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    let menu = NSMenu::new(marker);
    item.setMenu(Some(&menu));
    let mut bar = Bar {
        item,
        menu,
        target,
        last: Shown::default(),
    };
    rebuild(marker, &mut bar, Shown::default());
    BAR.with(|cell| *cell.borrow_mut() = Some(bar));
}

pub(crate) struct MacTray;

impl TrayPanel for MacTray {
    fn show(&self, shown: Shown) {
        later(move |marker| {
            BAR.with(|cell| {
                if let Some(bar) = cell.borrow_mut().as_mut() {
                    rebuild(marker, bar, shown);
                }
            });
        });
    }
}
