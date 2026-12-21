use std::time::Duration;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, StandardItem};
use ksni::{Icon, MenuItem, ToolTip};
use pith_core::{Look, PAUSED_GREY, TrayCommand, log, render_mark};

use super::autostart::Autostart;
use crate::apps::APPS;
use pith_shell::{Inbound, Inbox, Item, Shown, TrayPanel, items};

const NAME: &str = "Pith";
const ICON_SIZES: [u32; 4] = [16, 24, 32, 48];
const RETRY_DELAYS: [Duration; 4] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(16),
];

struct Menu {
    shown: Shown,
    autostart: Option<Autostart>,
    inbox: Inbox,
}

pub struct Tray(Handle<Menu>);

fn escaped(text: &str) -> String {
    text.replace('_', "__")
}

fn icon(size: u32, active: bool) -> Icon {
    let look = if active {
        Look::ON_DARK
    } else {
        Look::single(PAUSED_GREY)
    };
    let rgba = render_mark(size, &look);
    let data = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[red, green, blue, alpha]| [*alpha, *red, *green, *blue])
        .collect();
    let side = size as i32;
    Icon {
        width: side,
        height: side,
        data,
    }
}

fn command(text: String, enabled: bool, command: TrayCommand) -> MenuItem<Menu> {
    StandardItem {
        label: text,
        enabled,
        activate: Box::new(move |menu: &mut Menu| {
            menu.inbox.post(Inbound::Command(command.clone()));
        }),
        ..Default::default()
    }
    .into()
}

impl Menu {
    fn toggle_autostart(&mut self) {
        let Some(autostart) = &self.autostart else {
            return;
        };
        if let Err(error) = autostart
            .enabled()
            .and_then(|enabled| autostart.set(!enabled))
        {
            log(&format!("start at login not changed: {error}"));
        }
    }
}

fn render(item: Item) -> MenuItem<Menu> {
    match item {
        Item::Command {
            label,
            enabled,
            command: tray_command,
        } => command(escaped(&label), enabled, tray_command),
        Item::Info(text) => StandardItem {
            label: escaped(&text),
            enabled: false,
            ..Default::default()
        }
        .into(),
        Item::Separator => MenuItem::Separator,
        Item::StartAtLogin(checked) => CheckmarkItem {
            label: "Start at login".to_string(),
            checked,
            activate: Box::new(Menu::toggle_autostart),
            ..Default::default()
        }
        .into(),
    }
}

impl ksni::Tray for Menu {
    fn id(&self) -> String {
        NAME.to_lowercase()
    }

    fn title(&self) -> String {
        NAME.to_string()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        ICON_SIZES
            .map(|size| icon(size, self.shown.view.active))
            .into()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: NAME.to_string(),
            description: self.shown.view.status.clone(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.inbox.post(Inbound::Command(TrayCommand::Open));
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let start_at_login = self
            .autostart
            .as_ref()
            .map(|autostart| autostart.enabled().unwrap_or(false));
        items(&self.shown, &APPS, start_at_login)
            .into_iter()
            .map(render)
            .collect()
    }
}

fn start(inbox: &Inbox, autostart: Option<&Autostart>) -> Option<Tray> {
    Menu {
        shown: Shown::default(),
        autostart: autostart.cloned(),
        inbox: inbox.clone(),
    }
    .spawn()
    .map(Tray)
    .map_err(|error| log(&format!("no tray icon: {error}")))
    .ok()
}

fn retry(inbox: Inbox, autostart: Option<Autostart>) {
    std::thread::spawn(move || {
        for delay in RETRY_DELAYS {
            std::thread::sleep(delay);
            if let Some(tray) = start(&inbox, autostart.as_ref()) {
                inbox.post(Inbound::Tray(Box::new(tray)));
                return;
            }
        }
        inbox.post(Inbound::NoTray);
    });
}

impl Tray {
    pub fn spawn(inbox: Inbox, autostart: Option<Autostart>) -> Option<Self> {
        let tray = start(&inbox, autostart.as_ref());
        if tray.is_none() {
            retry(inbox, autostart);
        }
        tray
    }
}

impl TrayPanel for Tray {
    fn show(&self, shown: Shown) {
        self.0.update(|menu| menu.shown = shown);
    }
}
