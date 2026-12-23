use std::sync::OnceLock;
use std::time::Duration;

use async_io::Timer;
use futures_lite::future::block_on;
use pith_core::TrayCommand;
use zbus::Connection;
use zbus::connection::Builder;

use crate::bounded::{DEADLINE, within};
use pith_shell::{Inbound, Inbox, Stroke};

pub(crate) const NAME: &str = "org.pith.Pith";
pub(crate) const PATH: &str = "/org/pith/Pith";
pub(crate) const PRESS: &str = "Press";
const OPEN: &str = "Open";
const ATTEMPTS: usize = 3;
const RETRY_DELAY: Duration = Duration::from_millis(200);

type Activation = Box<dyn Fn(usize) + Send + Sync>;

static OWNED: OnceLock<Connection> = OnceLock::new();
static ACTIVATION: OnceLock<Activation> = OnceLock::new();

pub(crate) fn set_activation(handler: Activation) {
    let _ = ACTIVATION.set(handler);
}

pub(crate) fn owned_connection() -> Option<Connection> {
    OWNED.get().cloned()
}

pub(crate) async fn session_bus() -> zbus::Result<Connection> {
    match owned_connection() {
        Some(connection) => Ok(connection),
        None => Connection::session().await,
    }
}

struct Remote {
    inbox: Inbox,
}

#[zbus::interface(name = "org.pith.Pith")]
impl Remote {
    fn open(&self) {
        self.inbox.post(Inbound::Command(TrayCommand::Open));
    }

    fn activate(&self, index: i32) {
        if let (Some(handler), Ok(index)) = (ACTIVATION.get(), usize::try_from(index)) {
            handler(index);
        }
    }

    fn press(&self, id: i32) {
        if !super::session::wayland_socket() {
            return;
        }
        self.inbox.post(Inbound::Key(Stroke {
            keycode: u32::try_from(id).unwrap_or_default(),
            state: 0,
            time: 0,
            repeat: false,
        }));
    }
}

pub struct Instance {
    _connection: Option<Connection>,
    unchecked: Option<String>,
}

impl Instance {
    pub fn unchecked(&self) -> Option<&str> {
        self.unchecked.as_deref()
    }
}

async fn reveal() -> zbus::Result<()> {
    let connection = Connection::session().await?;
    connection
        .call_method(Some(NAME), PATH, Some(NAME), OPEN, &())
        .await?;
    Ok(())
}

async fn serve(inbox: Inbox) -> zbus::Result<Connection> {
    let connection = Builder::session()?
        .name(NAME)?
        .allow_name_replacements(false)
        .replace_existing_names(false)
        .serve_at(PATH, Remote { inbox })?
        .build()
        .await?;
    let _ = OWNED.set(connection.clone());
    Ok(connection)
}

async fn claim(inbox: Inbox) -> zbus::Result<Option<Instance>> {
    for _ in 0..ATTEMPTS {
        let (connection, unchecked) = match serve(inbox.clone()).await {
            Ok(connection) => (Some(connection), None),
            Err(zbus::Error::NameTaken) => {
                if let Some(Ok(())) = within(DEADLINE, reveal()).await {
                    return Ok(None);
                }
                Timer::after(RETRY_DELAY).await;
                continue;
            }
            Err(error) => (None, Some(error.to_string())),
        };
        return Ok(Some(Instance {
            _connection: connection,
            unchecked,
        }));
    }
    Err(zbus::Error::NameTaken)
}

pub fn single_instance(inbox: Inbox) -> zbus::Result<Option<Instance>> {
    block_on(claim(inbox))
}
