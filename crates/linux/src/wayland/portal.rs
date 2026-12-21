use std::collections::HashMap;
use std::fs::{DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use directories::BaseDirs;
use futures_lite::StreamExt;
use futures_lite::future::block_on;
use pith_core::{Chord, Key, log};
use pith_shell::Fault;
use zbus::message::Type;
use zbus::zvariant::{DynamicType, ObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

use super::keys::Keystrokes;
use crate::bounded::within;

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.RemoteDesktop";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const RESPONSE: &str = "Response";
const KEYBOARD: u32 = 1;
const PERSIST_UNTIL_REVOKED: u32 = 2;
const PRESSED: u32 = 1;
const RELEASED: u32 = 0;
const APPROVAL_WAIT: Duration = Duration::from_secs(120);
const CALL_WAIT: Duration = Duration::from_secs(5);
const SETTLE: Duration = Duration::from_millis(40);
const DIRECTORY: &str = "pith";
const TOKEN_FILE: &str = "remote-desktop-token";
const KEYSYM_TAB: i32 = 0xff09;
const KEYSYM_RIGHT: i32 = 0xff53;
const KEYSYM_ESCAPE: i32 = 0xff1b;
const KEYSYM_SPACE: i32 = 0x20;
const KEYSYM_F1: i32 = 0xffbe;
const KEYSYM_CONTROL: i32 = 0xffe3;
const KEYSYM_SHIFT: i32 = 0xffe1;
const KEYSYM_ALT: i32 = 0xffe9;
const KEYSYM_SUPER: i32 = 0xffeb;

static TOKENS: AtomicU32 = AtomicU32::new(0);

struct Session {
    connection: Connection,
    handle: String,
}

pub struct Portal {
    session: Arc<Mutex<Option<Session>>>,
}

fn keysyms(chord: &Chord) -> Option<(Vec<i32>, i32)> {
    let key = match chord.key {
        Key::Tab => KEYSYM_TAB,
        Key::Right => KEYSYM_RIGHT,
        Key::Escape => KEYSYM_ESCAPE,
        Key::Space => KEYSYM_SPACE,
        Key::Function(number) => KEYSYM_F1 + i32::from(number) - 1,
        Key::Char(letter) if letter.is_ascii_alphanumeric() => {
            i32::from(u8::try_from(letter.to_ascii_lowercase()).ok()?)
        }
        Key::Char(_) => return None,
    };
    let held = [
        (chord.ctrl, KEYSYM_CONTROL),
        (chord.shift, KEYSYM_SHIFT),
        (chord.alt, KEYSYM_ALT),
        (chord.win, KEYSYM_SUPER),
    ];
    let modifiers = held
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, keysym)| keysym)
        .collect();
    Some((modifiers, key))
}

fn token() -> String {
    format!(
        "pith_{}_{}",
        std::process::id(),
        TOKENS.fetch_add(1, Ordering::Relaxed)
    )
}

fn options<'a>(
    token: &'a str,
    extra: impl IntoIterator<Item = (&'static str, Value<'a>)>,
) -> HashMap<&'static str, Value<'a>> {
    std::iter::once(("handle_token", Value::from(token)))
        .chain(extra)
        .collect()
}

fn request_path(connection: &Connection, token: &str) -> zbus::Result<String> {
    let unique = connection
        .unique_name()
        .ok_or_else(|| zbus::Error::Failure("no bus name".into()))?;
    let sender = unique.as_str().trim_start_matches(':').replace('.', "_");
    Ok(format!("{PATH}/request/{sender}/{token}"))
}

async fn ask<B>(
    connection: &Connection,
    member: &str,
    wait: Duration,
    token: &str,
    body: &B,
) -> zbus::Result<HashMap<String, OwnedValue>>
where
    B: serde::Serialize + DynamicType,
{
    let request = request_path(connection, token)?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(REQUEST_INTERFACE)?
        .member(RESPONSE)?
        .path(request.as_str())?
        .build();
    let mut answers = MessageStream::for_match_rule(rule, connection, None).await?;
    connection
        .call_method(Some(SERVICE), PATH, Some(INTERFACE), member, body)
        .await?;
    let message = within(wait, answers.next())
        .await
        .flatten()
        .ok_or_else(|| zbus::Error::Failure("the portal did not answer".into()))??;
    let (code, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
    if code != 0 {
        return Err(zbus::Error::Failure(
            "Pith was not allowed to press keys".into(),
        ));
    }
    Ok(results)
}

fn token_file() -> Option<std::path::PathBuf> {
    Some(BaseDirs::new()?.data_dir().join(DIRECTORY).join(TOKEN_FILE))
}

fn saved_token() -> Option<String> {
    let text = std::fs::read_to_string(token_file()?).ok()?;
    Some(text.trim().to_string()).filter(|text| !text.is_empty())
}

fn write_private(path: &Path, token: &str) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("the token file has no directory"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)?;
    let staged = path.with_extension("new");
    let _ = std::fs::remove_file(&staged);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&staged)?;
    file.write_all(token.as_bytes())?;
    std::fs::rename(staged, path)
}

fn save_token(token: &str) {
    let Some(path) = token_file() else { return };
    if let Err(error) = write_private(&path, token) {
        log(&format!("remote desktop token not saved: {error}"));
    }
}

fn text(results: &mut HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    String::try_from(results.remove(key)?).ok()
}

async fn open() -> zbus::Result<Session> {
    let connection = Connection::session().await?;
    let session_token = token();
    let created_token = token();
    let mut created = ask(
        &connection,
        "CreateSession",
        CALL_WAIT,
        &created_token,
        &(options(
            &created_token,
            [("session_handle_token", Value::from(session_token.as_str()))],
        ),),
    )
    .await?;
    let handle = text(&mut created, "session_handle")
        .ok_or_else(|| zbus::Error::Failure("no session handle".into()))?;
    let session = ObjectPath::try_from(handle.as_str())?;
    let restore = saved_token();
    let mut extra = vec![
        ("types", Value::from(KEYBOARD)),
        ("persist_mode", Value::from(PERSIST_UNTIL_REVOKED)),
    ];
    if let Some(restore) = restore.as_deref() {
        extra.push(("restore_token", Value::from(restore)));
    }
    let selected_token = token();
    ask(
        &connection,
        "SelectDevices",
        CALL_WAIT,
        &selected_token,
        &(&session, options(&selected_token, extra)),
    )
    .await?;
    let started_token = token();
    let mut started = ask(
        &connection,
        "Start",
        APPROVAL_WAIT,
        &started_token,
        &(&session, "", options(&started_token, [])),
    )
    .await?;
    if let Some(fresh) = text(&mut started, "restore_token") {
        save_token(&fresh);
    }
    Ok(Session { connection, handle })
}

async fn notify(session: &Session, keysym: i32, state: u32) -> zbus::Result<()> {
    let handle = ObjectPath::try_from(session.handle.as_str())?;
    session
        .connection
        .call_method(
            Some(SERVICE),
            PATH,
            Some(INTERFACE),
            "NotifyKeyboardKeysym",
            &(&handle, HashMap::<&str, Value>::new(), keysym, state),
        )
        .await?;
    Ok(())
}

async fn tap(session: &Session, modifiers: &[i32], key: i32) -> zbus::Result<()> {
    for keysym in modifiers {
        notify(session, *keysym, PRESSED).await?;
    }
    notify(session, key, PRESSED).await?;
    notify(session, key, RELEASED).await?;
    for keysym in modifiers.iter().rev() {
        notify(session, *keysym, RELEASED).await?;
    }
    Ok(())
}

impl Portal {
    pub fn start() -> Self {
        let session = Arc::new(Mutex::new(None));
        let shared = session.clone();
        std::thread::spawn(move || match block_on(open()) {
            Ok(opened) => *shared.lock().unwrap_or_else(PoisonError::into_inner) = Some(opened),
            Err(error) => log(&format!("remote desktop portal: {error}")),
        });
        Self { session }
    }
}

impl Keystrokes for Portal {
    fn press(&self, chord: &Chord) -> Result<(), Fault> {
        let (modifiers, key) = keysyms(chord).ok_or_else(|| Fault::new("that key has no name"))?;
        let guard = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        let session = guard.as_ref().ok_or_else(|| {
            Fault::new("Pith is not allowed to press keys here; allow remote control for Pith when the desktop asks")
        })?;
        let outcome = match block_on(within(CALL_WAIT, tap(session, &modifiers, key))) {
            Some(outcome) => outcome.map_err(Fault::of),
            None => Err(Fault::new("the portal did not answer")),
        };
        std::thread::sleep(SETTLE);
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_become_keysyms() {
        let (modifiers, key) = keysyms(&Chord::parse("Ctrl+Shift+J").unwrap()).unwrap();
        assert_eq!(modifiers, vec![KEYSYM_CONTROL, KEYSYM_SHIFT]);
        assert_eq!(key, 0x6a);
        let (modifiers, key) = keysyms(&Chord::plain(Key::Tab)).unwrap();
        assert!(modifiers.is_empty());
        assert_eq!(key, 0xff09);
        assert_eq!(keysyms(&Chord::plain(Key::Function(2))).unwrap().1, 0xffbf);
    }
}
