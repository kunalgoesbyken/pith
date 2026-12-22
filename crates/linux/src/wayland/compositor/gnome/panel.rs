use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_lite::future::block_on;
use pith_core::log;
use pith_shell::{Inbound, Inbox, Item, Shown, TrayPanel, items};
use zbus::Connection;

use super::{PATH, SHELL};
use crate::apps::APPS;
use crate::bounded::{DEADLINE, within};
use crate::host::{Autostart, owned_connection, set_activation};

const SET_MENU: &str = "SetMenu";
const LOGIN_LABEL: &str = "Start at login";
const COMMAND: u32 = 0;
const INFO: u32 = 1;
const SEPARATOR: u32 = 2;
const CHECK: u32 = 3;
const ATTEMPTS: usize = 5;
const RETRY_DELAY: Duration = Duration::from_millis(200);

type Row = (String, u32, bool, bool);

#[derive(Default)]
struct State {
    shown: Option<Shown>,
    items: Vec<Item>,
}

struct Inner {
    state: Mutex<State>,
    pushes: Mutex<Sender<Vec<Row>>>,
    inbox: Inbox,
    autostart: Option<Autostart>,
}

pub struct Panel(Arc<Inner>);

fn row(item: &Item) -> Row {
    match item {
        Item::Command { label, enabled, .. } => (label.clone(), COMMAND, *enabled, false),
        Item::Info(text) => (text.clone(), INFO, false, false),
        Item::Separator => (String::new(), SEPARATOR, false, false),
        Item::StartAtLogin(checked) => (LOGIN_LABEL.to_string(), CHECK, true, *checked),
    }
}

impl Inner {
    fn locked(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self) {
        let mut state = self.locked();
        let Some(shown) = state.shown.clone() else {
            return;
        };
        let login = self
            .autostart
            .as_ref()
            .map(|autostart| autostart.enabled().unwrap_or(false));
        state.items = items(&shown, &APPS, login);
        let rows: Vec<Row> = state.items.iter().map(row).collect();
        drop(state);
        let pushes = self.pushes.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = pushes.send(rows);
    }

    fn activate(&self, index: usize) {
        let item = self.locked().items.get(index).cloned();
        match item {
            Some(Item::Command {
                enabled: true,
                command,
                ..
            }) => self.inbox.post(Inbound::Command(command)),
            Some(Item::StartAtLogin(_)) => {
                if let Some(autostart) = &self.autostart
                    && let Err(error) = autostart.toggle()
                {
                    log(&format!("start at login not changed: {error}"));
                }
                self.push();
            }
            _ => {}
        }
    }
}

fn send(connection: &Connection, rows: Vec<Row>) -> Result<(), String> {
    let body = (rows,);
    let call = connection.call_method(Some(SHELL), PATH, Some(SHELL), SET_MENU, &body);
    match block_on(within(DEADLINE, call)) {
        Some(Ok(_)) => Ok(()),
        Some(Err(error)) => Err(error.to_string()),
        None => Err("the GNOME Shell extension did not answer".to_string()),
    }
}

fn deliver(connection: &Connection, rows: &Receiver<Vec<Row>>) {
    while let Ok(mut latest) = rows.recv() {
        while let Ok(newer) = rows.try_recv() {
            latest = newer;
        }
        for attempt in 1..=ATTEMPTS {
            match send(connection, latest.clone()) {
                Ok(()) => break,
                Err(error) if attempt == ATTEMPTS => {
                    log(&format!("gnome shell menu not shown: {error}"));
                }
                Err(_) => std::thread::sleep(RETRY_DELAY),
            }
        }
    }
}

impl Panel {
    pub fn start(inbox: Inbox, autostart: Option<Autostart>) -> Option<Self> {
        let connection = owned_connection()?;
        let (pushes, rows) = channel();
        std::thread::Builder::new()
            .name("pith-panel".into())
            .spawn(move || deliver(&connection, &rows))
            .ok()?;
        let inner = Arc::new(Inner {
            state: Mutex::new(State::default()),
            pushes: Mutex::new(pushes),
            inbox,
            autostart,
        });
        let handler = inner.clone();
        set_activation(Box::new(move |index| handler.activate(index)));
        let panel = Self(inner);
        panel.show(Shown::default());
        Some(panel)
    }
}

impl TrayPanel for Panel {
    fn show(&self, shown: Shown) {
        self.0.locked().shown = Some(shown);
        self.0.push();
    }
}
