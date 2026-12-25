mod appearance;
mod compositor;
mod keys;
mod layer;
mod portal;
mod typist;
mod wire;

use std::path::Path;
use std::sync::Arc;

use pith_core::{Config, Rect};
use pith_shell::{Capture, Fault, Frames, Inbox, Overlay, TrayPanel, refusal, unmet};

use crate::backend::Backend;
use crate::host::Autostart;
use appearance::Appearance;
use compositor::Compositor;
use keys::{Keys, Keystrokes};
use layer::Pane;
use portal::Portal;
use typist::Typist;
use wire::{Wire, requirements};

struct Focused(Arc<dyn Compositor>);

impl Frames for Focused {
    fn focused(&self) -> Option<Rect> {
        self.0.focused()
    }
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
    let layered = !compositor::is_gnome(&name);
    refusal(&name, &unmet(&globals, &requirements(layered)))
        .or_else(|| (!compositor::present()).then(|| compositor::absent(&name)))
        .or_else(|| compositor::missing_tool(&name))
        .or_else(compositor::stale_extension)
}

pub fn panel(inbox: &Inbox, autostart: Option<&Autostart>) -> Option<Box<dyn TrayPanel + Send>> {
    compositor::panel(inbox, autostart)
}

pub fn install_gnome_extension() -> Result<String, String> {
    compositor::install_gnome_extension()
}

pub fn presenter(wire: &Arc<Wire>, compositor: &Arc<dyn Compositor>, opacity: u8) -> Overlay {
    let canvas = compositor
        .canvas()
        .unwrap_or_else(|| Box::new(Pane::new(wire.clone())));
    Overlay::new(
        canvas,
        Box::new(wire.monitors()),
        Box::new(Appearance::watch()),
        opacity,
    )
}

pub fn connect(inbox: &Inbox) -> Result<(Arc<Wire>, Arc<dyn Compositor>), Fault> {
    let wire = Wire::connect(inbox.clone()).map_err(Fault::new)?;
    let compositor = compositor::detect(inbox)
        .ok_or_else(|| Fault::new(compositor::absent(&compositor::name())))?;
    Ok((wire, compositor))
}

pub fn keys(
    wire: &Arc<Wire>,
    compositor: &Arc<dyn Compositor>,
    data_dir: Option<&Path>,
) -> Capture {
    let typist: Arc<dyn Keystrokes> = compositor
        .keystrokes()
        .or_else(|| Typist::new(wire).map(|typist| Arc::new(typist) as Arc<dyn Keystrokes>))
        .unwrap_or_else(|| Arc::new(Portal::start(data_dir.map(Path::to_path_buf))));
    Capture::new(Keys::new(compositor.clone(), typist))
}

pub fn backend(inbox: &Inbox, config: &Config, data_dir: Option<&Path>) -> Result<Backend, Fault> {
    let (wire, compositor) = connect(inbox)?;
    Ok(Backend {
        presenter: Box::new(presenter(&wire, &compositor, config.ghost_opacity)),
        capture: keys(&wire, &compositor, data_dir),
        paster: None,
        monitors: Box::new(wire.monitors()),
        frames: Some(Box::new(Focused(compositor))),
    })
}

#[cfg(feature = "e2e")]
pub fn focused(compositor: Arc<dyn Compositor>) -> Box<dyn Frames + Send> {
    Box::new(Focused(compositor))
}
