use std::process::{Command, Stdio};
use std::time::Duration;

use async_io::Timer;
use pith_core::log;
use zbus::Connection;
use zbus::connection::Builder;
use zbus::zvariant::{OwnedValue, Value};

use super::Backoff;
use crate::bounded::{DEADLINE, within};

const SERVICE: &str = "org.freedesktop.IBus";
const PATH: &str = "/org/freedesktop/IBus";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const GLOBAL_ENGINE: &str = "GlobalEngine";
const ADDRESS_VARIABLE: &str = "IBUS_ADDRESS";
const TOOL: &str = "ibus";
const ADDRESS_ARGUMENT: &str = "address";
const LAYOUT_PREFIX: &str = "xkb:";
const NAME_FIELD: usize = 2;
const TOOL_POLL: Duration = Duration::from_millis(10);
const TOOL_POLLS: u32 = 50;

#[derive(Default)]
pub(super) struct IBus {
    connection: Option<Connection>,
    backoff: Backoff,
    missing: bool,
}

fn engine_name(mut value: &Value<'_>) -> Option<String> {
    while let Value::Value(inner) = value {
        value = inner;
    }
    let Value::Structure(structure) = value else {
        return None;
    };
    match structure.fields().get(NAME_FIELD)? {
        Value::Str(name) => Some(name.to_string()),
        _ => None,
    }
}

async fn address_from_tool() -> Result<Option<String>, std::io::Error> {
    let mut child = Command::new(TOOL)
        .arg(ADDRESS_ARGUMENT)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    for _ in 0..TOOL_POLLS {
        if child.try_wait()?.is_some() {
            let output = child.wait_with_output()?;
            let address = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Ok((!address.is_empty()).then_some(address));
        }
        Timer::after(TOOL_POLL).await;
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(None)
}

impl IBus {
    pub(super) async fn composes(&mut self) -> bool {
        if self.connection.is_none() {
            if self.missing || !self.backoff.open() {
                return false;
            }
            self.connection = self.connect().await;
            if self.connection.is_none() {
                self.backoff.later();
                return false;
            }
        }
        self.engine()
            .await
            .is_some_and(|name| !name.starts_with(LAYOUT_PREFIX))
    }

    async fn address(&mut self) -> Option<String> {
        if let Some(address) = std::env::var(ADDRESS_VARIABLE)
            .ok()
            .filter(|address| !address.is_empty())
        {
            return Some(address);
        }
        match address_from_tool().await {
            Ok(address) => address,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.missing = true;
                None
            }
            Err(error) => {
                log(&format!("{TOOL} {ADDRESS_ARGUMENT} failed: {error}"));
                None
            }
        }
    }

    async fn connect(&mut self) -> Option<Connection> {
        let address = self.address().await?;
        let builder = Builder::address(address.as_str()).ok()?;
        within(DEADLINE, builder.build()).await?.ok()
    }

    async fn engine(&mut self) -> Option<String> {
        let connection = self.connection.as_ref()?;
        let reply = within(
            DEADLINE,
            connection.call_method(
                Some(SERVICE),
                PATH,
                Some(PROPERTIES),
                "Get",
                &(SERVICE, GLOBAL_ENGINE),
            ),
        )
        .await?;
        match reply {
            Ok(message) => {
                let value: OwnedValue = message.body().deserialize().ok()?;
                engine_name(&value)
            }
            Err(zbus::Error::MethodError(..)) => None,
            Err(error) => {
                log(&format!("ibus input method check failed: {error}"));
                self.connection = None;
                None
            }
        }
    }
}
