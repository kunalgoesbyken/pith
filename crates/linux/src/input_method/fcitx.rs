use pith_core::log;
use zbus::Connection;
use zbus::fdo::DBusProxy;
use zbus::names::BusName;

use super::Backoff;
use crate::bounded::{DEADLINE, within};

const SERVICE: &str = "org.fcitx.Fcitx5";
const PATH: &str = "/controller";
const INTERFACE: &str = "org.fcitx.Fcitx.Controller1";
const CURRENT: &str = "CurrentInputMethod";
const KEYBOARD_PREFIX: &str = "keyboard-";

#[derive(Default)]
pub(super) struct Fcitx {
    connection: Option<Connection>,
    backoff: Backoff,
}

async fn running(connection: &Connection) -> Option<bool> {
    let bus = within(DEADLINE, DBusProxy::new(connection)).await?.ok()?;
    let name = BusName::try_from(SERVICE).ok()?;
    within(DEADLINE, bus.name_has_owner(name)).await?.ok()
}

impl Fcitx {
    pub(super) async fn composes(&mut self) -> bool {
        if !self.backoff.open() {
            return false;
        }
        let name = match self.current().await {
            Some(name) => name,
            None => {
                self.backoff.later();
                return false;
            }
        };
        !name.is_empty() && !name.starts_with(KEYBOARD_PREFIX)
    }

    async fn current(&mut self) -> Option<String> {
        if self.connection.is_none() {
            self.connection = within(DEADLINE, Connection::session())
                .await
                .and_then(Result::ok);
        }
        let connection = self.connection.as_ref()?;
        if !running(connection).await? {
            return None;
        }
        let reply = within(
            DEADLINE,
            connection.call_method(Some(SERVICE), PATH, Some(INTERFACE), CURRENT, &()),
        )
        .await?;
        match reply {
            Ok(message) => message.body().deserialize::<String>().ok(),
            Err(zbus::Error::MethodError(..)) => None,
            Err(error) => {
                log(&format!("fcitx input method check failed: {error}"));
                self.connection = None;
                None
            }
        }
    }
}
