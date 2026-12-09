mod compositor;
mod keys;
mod layer;
mod typist;
mod wire;

use std::sync::Arc;

use pith_core::{Config, Rect, Rgb};
use pith_shell::{Backdrop, Capture, Fault, Frames, Inbox, Overlay, refusal, unmet};

use crate::backend::Backend;
use compositor::Compositor;
use keys::Keys;
use layer::Pane;
use typist::Typist;
use wire::{REQUIREMENTS, Wire};

struct Focused(Arc<dyn Compositor>);

impl Frames for Focused {
    fn focused(&self) -> Option<Rect> {
        self.0.focused()
    }
}

struct Unsampled;

impl Backdrop for Unsampled {
    fn sample(&self, _: Rect, _: i32, _: bool) -> Option<Rgb> {
        None
    }
}

fn unlocated(name: &str) -> String {
    format!(
        "Pith needs {name} to say where windows are and to take key bindings, and only sway and Hyprland do that so far. Use an X11 session, sway or Hyprland. See the Linux section of the README."
    )
}

pub fn unsupported() -> Option<String> {
    let globals = match wire::globals() {
        Ok(globals) => globals,
        Err(error) => {
            return Some(format!(
                "Pith could not reach the Wayland compositor: {error}. See the Linux section of the README."
            ));
        }
    };
    let name = compositor::name();
    refusal(&name, &unmet(&globals, &REQUIREMENTS))
        .or_else(|| compositor::detect().is_none().then(|| unlocated(&name)))
}

pub fn presenter(wire: &Arc<Wire>, opacity: u8) -> Overlay {
    Overlay::new(
        Box::new(Pane::new(wire.clone())),
        Box::new(wire.monitors()),
        Box::new(Unsampled),
        opacity,
    )
}

pub fn connect(inbox: &Inbox) -> Result<(Arc<Wire>, Arc<dyn Compositor>), Fault> {
    let wire = Wire::connect(inbox.clone()).map_err(Fault::new)?;
    let compositor =
        compositor::detect().ok_or_else(|| Fault::new(unlocated(&compositor::name())))?;
    Ok((wire, compositor))
}

pub fn keys(wire: &Arc<Wire>, compositor: &Arc<dyn Compositor>) -> Capture {
    Capture::new(Keys::new(compositor.clone(), Typist::new(wire.clone())))
}

pub fn backend(inbox: &Inbox, config: &Config) -> Result<Backend, Fault> {
    let (wire, compositor) = connect(inbox)?;
    Ok(Backend {
        presenter: Box::new(presenter(&wire, config.ghost_opacity)),
        capture: keys(&wire, &compositor),
        paster: None,
        monitors: Box::new(wire.monitors()),
        frames: Some(Box::new(Focused(compositor))),
    })
}

#[cfg(feature = "e2e")]
pub fn focused(compositor: Arc<dyn Compositor>) -> Box<dyn Frames + Send> {
    Box::new(Focused(compositor))
}
