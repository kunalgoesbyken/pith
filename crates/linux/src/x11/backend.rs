use pith_core::{Config, log};
use pith_shell::{Capture, Current, Fault, Held, Inbound, Inbox, Paster};

use super::{Clipboard, Desktop, Display, DisplayError, Grabs, listen, overlay};
use crate::backend::Backend;

pub fn backend(
    inbox: &Inbox,
    config: &Config,
    held: &Held,
    current: &Current,
) -> Result<Backend, DisplayError> {
    let display = Display::connect()?;
    let desktop = Desktop::new(display.clone())?;
    let grabs = Grabs::new(display.clone())?;
    let presenter = overlay(display.clone(), desktop.clone(), config.ghost_opacity)?;
    let paster = Clipboard::spawn(
        current.clone(),
        {
            let unpasted = inbox.clone();
            move || unpasted.post(Inbound::Unpasted)
        },
        {
            let failures = inbox.clone();
            move |error| failures.post(Inbound::Failed(Fault::of(error)))
        },
    )
    .map_err(|error| log(&format!("clipboard unavailable: {error}")))
    .ok();
    let (keys, closed) = (inbox.clone(), inbox.clone());
    let _listener = listen(
        display,
        grabs.clone(),
        desktop.clone(),
        held.clone(),
        move |stroke| keys.post(Inbound::Key(stroke)),
        move |error| closed.post(Inbound::Failed(Fault::of(error))),
    );
    Ok(Backend {
        presenter: Box::new(presenter),
        capture: Capture::new(grabs),
        paster: paster.map(|paster| Box::new(paster) as Box<dyn Paster>),
        monitors: Box::new(desktop),
        frames: None,
    })
}
