use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use futures_lite::StreamExt;
use futures_lite::future::block_on;
use pith_core::{Chord, Key, Rect, log};
use pith_shell::{Inbound, Inbox, Stroke};
use zbus::connection::Builder;
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream};

use super::Compositor;
use crate::bounded::{DEADLINE, STARTUP_DEADLINE, within};

const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const KWIN: &str = "org.kde.KWin";
const SCRIPTING_PATH: &str = "/Scripting";
const SCRIPTING: &str = "org.kde.kwin.Scripting";
const SCRIPT: &str = "org.kde.kwin.Script";
const SCRIPT_PREFIX: &str = "pith-frame";
const SCRIPT_SOURCE: &str = include_str!("kwin.js");
const FRAME_SERVICE: &str = "org.pith.Pith.Frame";
const FRAME_PATH: &str = "/org/pith/Frame";
const FRAME_INTERFACE: &str = "org.pith.Frame";
const FRAME_METHOD: &str = "Set";
const ACCEL: &str = "org.kde.kglobalaccel";
const ACCEL_PATH: &str = "/kglobalaccel";
const ACCEL_INTERFACE: &str = "org.kde.KGlobalAccel";
const COMPONENT_INTERFACE: &str = "org.kde.kglobalaccel.Component";
const PRESSED: &str = "globalShortcutPressed";
const COMPONENT: &str = "pith";
const COMPONENT_TITLE: &str = "Pith";
const ACTION_PREFIX: &str = "key-";
const SET_PRESENT: u32 = 2;
const NO_AUTOLOADING: u32 = 4;
const KEY_ESCAPE: i32 = 0x0100_0000;
const KEY_TAB: i32 = 0x0100_0001;
const KEY_RIGHT: i32 = 0x0100_0014;
const KEY_F1: i32 = 0x0100_0030;
const KEY_SPACE: i32 = 0x20;
const LAST_FUNCTION: u8 = 35;
const SHIFT: i32 = 0x0200_0000;
const CTRL: i32 = 0x0400_0000;
const ALT: i32 = 0x0800_0000;
const META: i32 = 0x1000_0000;

type Frame = Arc<Mutex<Option<Rect>>>;

struct Receiver {
    frame: Frame,
}

#[zbus::interface(name = "org.pith.Frame")]
impl Receiver {
    fn set(&self, area: &str) {
        *self.frame.lock().unwrap_or_else(PoisonError::into_inner) = parse_area(area);
    }
}

pub struct Kwin {
    connection: Connection,
    frame: Frame,
    script: String,
}

fn parse_area(area: &str) -> Option<Rect> {
    let values: Vec<i32> = area
        .split(',')
        .map(|value| value.trim().parse().ok())
        .collect::<Option<_>>()?;
    match values[..] {
        [x, y, width, height] if width > 0 && height > 0 => Some(Rect {
            x,
            y,
            width,
            height,
        }),
        _ => None,
    }
}

fn qt_code(chord: &Chord) -> Option<i32> {
    let key = match chord.key {
        Key::Tab => KEY_TAB,
        Key::Right => KEY_RIGHT,
        Key::Escape => KEY_ESCAPE,
        Key::Space => KEY_SPACE,
        Key::Function(number) if (1..=LAST_FUNCTION).contains(&number) => {
            KEY_F1 + i32::from(number) - 1
        }
        Key::Char(letter) if letter.is_ascii_alphanumeric() => {
            i32::from(u8::try_from(letter.to_ascii_uppercase()).ok()?)
        }
        _ => return None,
    };
    let held = [
        (chord.ctrl, CTRL),
        (chord.shift, SHIFT),
        (chord.alt, ALT),
        (chord.win, META),
    ];
    Some(
        held.into_iter()
            .filter(|(on, _)| *on)
            .fold(key, |code, (_, flag)| code | flag),
    )
}

fn action(id: i32) -> Vec<String> {
    vec![
        COMPONENT.to_string(),
        format!("{ACTION_PREFIX}{id}"),
        COMPONENT_TITLE.to_string(),
        format!("{COMPONENT_TITLE} {ACTION_PREFIX}{id}"),
    ]
}

fn pressed(message: &Message) -> Option<u32> {
    let (component, name, _): (String, String, i64) = message.body().deserialize().ok()?;
    if component != COMPONENT {
        return None;
    }
    name.strip_prefix(ACTION_PREFIX)?.parse().ok()
}

fn script_name() -> String {
    format!("{SCRIPT_PREFIX}-{}", std::process::id())
}

fn service_name() -> String {
    format!("{FRAME_SERVICE}.p{}", std::process::id())
}

fn script_path(name: &str) -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("{name}.js"))
}

fn script() -> String {
    SCRIPT_SOURCE
        .replace("__SERVICE__", &service_name())
        .replace("__PATH__", FRAME_PATH)
        .replace("__INTERFACE__", FRAME_INTERFACE)
        .replace("__METHOD__", FRAME_METHOD)
}

async fn owned(connection: &Connection, name: &str) -> zbus::Result<bool> {
    let reply = connection
        .call_method(Some(BUS), BUS_PATH, Some(BUS), "NameHasOwner", &(name,))
        .await?;
    reply.body().deserialize()
}

async fn running() -> zbus::Result<bool> {
    let connection = Connection::session().await?;
    owned(&connection, KWIN).await
}

pub fn present() -> bool {
    matches!(block_on(within(DEADLINE, running())), Some(Ok(true)))
}

async fn accel<B>(connection: &Connection, member: &str, body: &B) -> zbus::Result<Message>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    connection
        .call_method(Some(ACCEL), ACCEL_PATH, Some(ACCEL_INTERFACE), member, body)
        .await
}

async fn sweep(connection: &Connection) {
    let listed = accel(connection, "allActionsForComponent", &(action(0),)).await;
    let Ok(listed) = listed else { return };
    let Ok(actions) = listed.body().deserialize::<Vec<Vec<String>>>() else {
        return;
    };
    for held in actions {
        if let Some(name) = held.get(1) {
            let _ = accel(connection, "unregister", &(COMPONENT, name.as_str())).await;
        }
    }
}

async fn listen(connection: &Connection, inbox: Inbox) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(COMPONENT_INTERFACE)?
        .member(PRESSED)?
        .build();
    let mut stream = MessageStream::for_match_rule(rule, connection, None).await?;
    std::thread::spawn(move || {
        block_on(async move {
            while let Some(Ok(message)) = stream.next().await {
                if let Some(id) = pressed(&message) {
                    inbox.post(Inbound::Key(Stroke {
                        keycode: id,
                        state: 0,
                        time: 0,
                    }));
                }
            }
        });
    });
    Ok(())
}

async fn scripting<B>(connection: &Connection, member: &str, body: &B) -> zbus::Result<Message>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    connection
        .call_method(Some(KWIN), SCRIPTING_PATH, Some(SCRIPTING), member, body)
        .await
}

async fn load(connection: &Connection, name: &str) -> zbus::Result<()> {
    let path = script_path(name);
    std::fs::write(&path, script())?;
    let loaded = scripting(
        connection,
        "loadScript",
        &(path.to_string_lossy().as_ref(), name),
    )
    .await?;
    let id: i32 = loaded.body().deserialize()?;
    if id < 0 {
        return Err(zbus::Error::Failure("kwin did not load the script".into()));
    }
    let mut last = None;
    for object in [format!("{SCRIPTING_PATH}/Script{id}"), format!("/{id}")] {
        match connection
            .call_method(Some(KWIN), object.as_str(), Some(SCRIPT), "run", &())
            .await
        {
            Ok(_) => return Ok(()),
            Err(error) => last = Some(error),
        }
    }
    Err(last.unwrap_or_else(|| zbus::Error::Failure("no script object".into())))
}

async fn connect(inbox: &Inbox) -> zbus::Result<Kwin> {
    let frame = Frame::default();
    let connection = Builder::session()?
        .name(service_name())?
        .serve_at(
            FRAME_PATH,
            Receiver {
                frame: frame.clone(),
            },
        )?
        .build()
        .await?;
    sweep(&connection).await;
    listen(&connection, inbox.clone()).await?;
    let script = script_name();
    load(&connection, &script).await?;
    Ok(Kwin {
        connection,
        frame,
        script,
    })
}

impl Kwin {
    pub fn start(inbox: &Inbox) -> Option<Self> {
        match block_on(within(STARTUP_DEADLINE, connect(inbox))) {
            Some(Ok(kwin)) => Some(kwin),
            Some(Err(error)) => {
                log(&format!("kwin: {error}"));
                None
            }
            None => {
                log("kwin: no answer");
                None
            }
        }
    }

    async fn register(&self, id: i32, code: i32) -> zbus::Result<bool> {
        let held = action(id);
        accel(&self.connection, "doRegister", &(&held,)).await?;
        let reply = accel(
            &self.connection,
            "setShortcut",
            &(&held, vec![code], SET_PRESENT | NO_AUTOLOADING),
        )
        .await?;
        let keys: Vec<i32> = reply.body().deserialize()?;
        if keys.is_empty() {
            self.release(id).await;
        }
        Ok(!keys.is_empty())
    }

    async fn release(&self, id: i32) {
        let name = format!("{ACTION_PREFIX}{id}");
        let _ = accel(&self.connection, "unregister", &(COMPONENT, name.as_str())).await;
    }
}

impl Compositor for Kwin {
    fn bind(&self, id: i32, chord: &Chord) -> bool {
        let Some(code) = qt_code(chord) else {
            return false;
        };
        match block_on(within(STARTUP_DEADLINE, self.register(id, code))) {
            Some(Ok(bound)) => bound,
            Some(Err(error)) => {
                log(&format!("kwin shortcut: {error}"));
                false
            }
            None => false,
        }
    }

    fn unbind(&self, id: i32, _: &Chord) {
        block_on(within(DEADLINE, self.release(id)));
    }

    fn focused(&self) -> Option<Rect> {
        *self.frame.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Kwin {
    fn drop(&mut self) {
        block_on(within(
            DEADLINE,
            scripting(&self.connection, "unloadScript", &(self.script.as_str(),)),
        ));
        let _ = std::fs::remove_file(script_path(&self.script));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(source: &str) -> Chord {
        Chord::parse(source).unwrap()
    }

    #[test]
    fn keys_become_qt_codes() {
        assert_eq!(qt_code(&chord("Tab")), Some(0x0100_0001));
        assert_eq!(qt_code(&chord("Ctrl+Space")), Some(0x0400_0020));
        assert_eq!(qt_code(&chord("Ctrl+Shift+J")), Some(0x0600_004a));
        assert_eq!(qt_code(&chord("Alt+Right")), Some(0x0900_0014));
        assert_eq!(qt_code(&chord("F5")), Some(0x0100_0034));
        assert_eq!(qt_code(&chord("Win+Tab")), Some(0x1100_0001));
    }

    #[test]
    fn areas_parse_only_when_complete() {
        let area = parse_area("10,20,300,40").unwrap();
        assert_eq!((area.x, area.y, area.width, area.height), (10, 20, 300, 40));
        assert!(parse_area("").is_none());
        assert!(parse_area("1,2,3").is_none());
        assert!(parse_area("1,2,0,4").is_none());
        assert!(parse_area("a,b,c,d").is_none());
    }

    #[test]
    fn actions_carry_their_id() {
        assert_eq!(action(7)[1], "key-7");
        assert_eq!(action(7)[0], COMPONENT);
    }

    #[test]
    fn the_script_has_no_placeholders_left() {
        assert!(!script().contains("__"));
    }
}
