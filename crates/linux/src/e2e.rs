use pith_shell::{Capture, Frames, Inbox, Monitors, Presenter};

use crate::host::{single_instance, wayland_socket};
use crate::{wayland, x11};

pub fn presenter(opacity: u8) -> Result<Box<dyn Presenter>, String> {
    if wayland_socket() {
        let (inbox, _received) = Inbox::channel();
        let _instance = single_instance(inbox.clone());
        let (wire, compositor) = wayland::connect(&inbox).map_err(|error| error.to_string())?;
        return Ok(Box::new(wayland::presenter(&wire, &compositor, opacity)));
    }
    let display = x11::Display::connect().map_err(|error| error.to_string())?;
    let desktop = x11::Desktop::new(display.clone()).map_err(|error| error.to_string())?;
    let overlay = x11::overlay(display, desktop, opacity).map_err(|error| error.to_string())?;
    Ok(Box::new(overlay))
}

pub type Sources = (Box<dyn Monitors + Send>, Option<Box<dyn Frames + Send>>);

pub fn sources() -> Result<Sources, String> {
    if wayland_socket() {
        let (inbox, _received) = Inbox::channel();
        let _instance = single_instance(inbox.clone());
        let (wire, compositor) = wayland::connect(&inbox).map_err(|error| error.to_string())?;
        return Ok((
            Box::new(wire.monitors()),
            Some(wayland::focused(compositor)),
        ));
    }
    let display = x11::Display::connect().map_err(|error| error.to_string())?;
    let desktop = x11::Desktop::new(display).map_err(|error| error.to_string())?;
    Ok((Box::new(desktop), None))
}

pub fn capture(inbox: &Inbox) -> Result<Capture, String> {
    let (wire, compositor) = wayland::connect(inbox).map_err(|error| error.to_string())?;
    Ok(wayland::keys(&wire, &compositor))
}
