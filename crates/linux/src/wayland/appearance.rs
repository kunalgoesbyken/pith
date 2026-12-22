use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};

use futures_lite::StreamExt;
use futures_lite::future::block_on;
use pith_core::{Rect, Rgb, log};
use pith_shell::Backdrop;
use zbus::message::Type;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

use crate::bounded::{DEADLINE, STARTUP_DEADLINE, within};
use crate::host::session_bus;

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";
const READ: &str = "Read";
const CHANGED: &str = "SettingChanged";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";
const PREFER_DARK: u32 = 1;
const DARK_BACKGROUND: Rgb = Rgb(0x1E_1E1E);

pub struct Appearance {
    dark: Arc<AtomicBool>,
}

fn is_dark(value: &Value<'_>) -> Option<bool> {
    match value {
        Value::Value(inner) => is_dark(inner),
        Value::U32(scheme) => Some(*scheme == PREFER_DARK),
        _ => None,
    }
}

async fn current(connection: &Connection) -> Option<bool> {
    let call = connection.call_method(
        Some(SERVICE),
        PATH,
        Some(INTERFACE),
        READ,
        &(NAMESPACE, KEY),
    );
    let reply = within(DEADLINE, call).await?.ok()?;
    let value: OwnedValue = reply.body().deserialize().ok()?;
    is_dark(&value)
}

async fn follow(dark: &AtomicBool, ready: &Sender<()>) -> zbus::Result<()> {
    let connection = session_bus().await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)?
        .interface(INTERFACE)?
        .member(CHANGED)?
        .path(PATH)?
        .build();
    let mut changes = MessageStream::for_match_rule(rule, &connection, None).await?;
    if let Some(now) = current(&connection).await {
        dark.store(now, Ordering::Relaxed);
    }
    let _ = ready.send(());
    while let Some(message) = changes.next().await {
        let (namespace, key, value): (String, String, OwnedValue) =
            message?.body().deserialize()?;
        if namespace == NAMESPACE
            && key == KEY
            && let Some(now) = is_dark(&value)
        {
            dark.store(now, Ordering::Relaxed);
        }
    }
    Ok(())
}

impl Appearance {
    pub fn watch() -> Self {
        let dark = Arc::new(AtomicBool::new(false));
        let (ready, first) = channel();
        let shared = dark.clone();
        let started = std::thread::Builder::new()
            .name("pith-appearance".into())
            .spawn(move || {
                if let Err(error) = block_on(follow(&shared, &ready)) {
                    log(&format!("color scheme not followed: {error}"));
                }
            });
        match started {
            Ok(_) => {
                let _ = first.recv_timeout(STARTUP_DEADLINE);
            }
            Err(error) => log(&format!("color scheme not followed: {error}")),
        }
        Self { dark }
    }
}

impl Backdrop for Appearance {
    fn sample(&self, _: Rect, _: i32, _: bool) -> Option<Rgb> {
        Some(if self.dark.load(Ordering::Relaxed) {
            DARK_BACKGROUND
        } else {
            Rgb::WHITE
        })
    }
}
