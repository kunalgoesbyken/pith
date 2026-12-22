use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pith_core::{Point, Size, log};
use pith_shell::{Canvas, Fault};
use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Proxy, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use super::wire::{State, Wire};

const NAMESPACE: &str = "pith-ghost";
const CONFIGURE_WAIT: Duration = Duration::from_secs(2);
const SLOW_CONFIGURE: Duration = Duration::from_millis(50);
const BYTES_PER_PIXEL: i32 = 4;
const IGNORE_ZONES: i32 = -1;

#[derive(Default)]
pub struct Gate {
    configured: Mutex<bool>,
    changed: Condvar,
    closed: AtomicBool,
}

impl Gate {
    pub fn open(&self) {
        *self
            .configured
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = true;
        self.changed.notify_all();
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.changed.notify_all();
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn wait(&self, limit: Duration) -> bool {
        let configured = self
            .configured
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (configured, _) = self
            .changed
            .wait_timeout_while(configured, limit, |configured| {
                !*configured && !self.closed.load(Ordering::SeqCst)
            })
            .unwrap_or_else(PoisonError::into_inner);
        *configured && !self.is_closed()
    }
}

struct Frame {
    buffer: WlBuffer,
    pool: WlShmPool,
}

impl Frame {
    fn destroy(self) {
        self.buffer.destroy();
        self.pool.destroy();
    }
}

struct Mapped {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    gate: Arc<Gate>,
    output: WlOutput,
    frame: Option<Frame>,
}

impl Mapped {
    fn destroy(self) {
        self.layer.destroy();
        self.surface.destroy();
        if let Some(frame) = self.frame {
            frame.destroy();
        }
    }
}

pub struct Pane {
    wire: Arc<Wire>,
    mapped: Option<Mapped>,
}

fn frame(shm: &WlShm, qh: &QueueHandle<State>, size: Size, pixels: &[u32]) -> Result<Frame, Fault> {
    let bytes: Vec<u8> = pixels
        .iter()
        .flat_map(|pixel| pixel.to_ne_bytes())
        .collect();
    let file = File::from(memfd_create("pith-overlay", MemfdFlags::CLOEXEC).map_err(Fault::of)?);
    file.write_all_at(&bytes, 0).map_err(Fault::of)?;
    let length = i32::try_from(bytes.len()).map_err(Fault::of)?;
    let pool = shm.create_pool(file.as_fd(), length, qh, ());
    let buffer = pool.create_buffer(
        0,
        size.width,
        size.height,
        size.width * BYTES_PER_PIXEL,
        Format::Argb8888,
        qh,
        (),
    );
    Ok(Frame { buffer, pool })
}

impl Pane {
    pub fn new(wire: Arc<Wire>) -> Self {
        Self { wire, mapped: None }
    }

    fn map(&self, output: &WlOutput, size: Size, margin: Point) -> Result<Mapped, Fault> {
        let wire = &self.wire;
        let layer_shell = wire
            .layer_shell
            .as_ref()
            .ok_or_else(|| Fault::new("the compositor has no layer shell to draw on"))?;
        let surface = wire.compositor.create_surface(&wire.qh, ());
        let gate = Arc::new(Gate::default());
        let layer = layer_shell.get_layer_surface(
            &surface,
            Some(output),
            Layer::Overlay,
            NAMESPACE.to_string(),
            &wire.qh,
            gate.clone(),
        );
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_exclusive_zone(IGNORE_ZONES);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(size.width as u32, size.height as u32);
        layer.set_margin(margin.y, 0, 0, margin.x);
        let region = wire.compositor.create_region(&wire.qh, ());
        surface.set_input_region(Some(&region));
        region.destroy();
        surface.commit();
        wire.connection.flush().map_err(Fault::of)?;
        let mapped = Mapped {
            surface,
            layer,
            gate: gate.clone(),
            output: output.clone(),
            frame: None,
        };
        let started = Instant::now();
        let configured = gate.wait(CONFIGURE_WAIT);
        let waited = started.elapsed();
        if waited > SLOW_CONFIGURE {
            log(&format!(
                "the compositor took {} ms to configure the overlay",
                waited.as_millis()
            ));
        }
        if configured {
            Ok(mapped)
        } else {
            mapped.destroy();
            Err(Fault::new("the compositor did not configure the overlay"))
        }
    }

    fn unmap(&mut self) {
        if let Some(mapped) = self.mapped.take() {
            mapped.destroy();
        }
    }
}

impl Canvas for Pane {
    fn has_alpha(&self) -> bool {
        true
    }

    fn visible(&self) -> bool {
        self.mapped.is_some()
    }

    fn present(&mut self, at: Point, size: Size, pixels: &[u32]) -> Result<(), Fault> {
        let (output, area) = self
            .wire
            .output_at(at)
            .ok_or_else(|| Fault::new("no output to draw on"))?;
        let margin = Point {
            x: at.x - area.x,
            y: at.y - area.y,
        };
        let stale = self
            .mapped
            .as_ref()
            .is_none_or(|mapped| mapped.output.id() != output.id() || mapped.gate.is_closed());
        if stale {
            self.unmap();
            self.mapped = Some(self.map(&output, size, margin)?);
        }
        let Some(mapped) = self.mapped.as_mut() else {
            return Ok(());
        };
        mapped.layer.set_size(size.width as u32, size.height as u32);
        mapped.layer.set_margin(margin.y, 0, 0, margin.x);
        let fresh = frame(&self.wire.shm, &self.wire.qh, size, pixels)?;
        mapped.surface.attach(Some(&fresh.buffer), 0, 0);
        mapped.surface.damage_buffer(0, 0, size.width, size.height);
        mapped.surface.commit();
        if let Some(old) = mapped.frame.replace(fresh) {
            old.destroy();
        }
        self.wire.connection.flush().map_err(Fault::of)
    }

    fn hide(&mut self) -> Result<(), Fault> {
        self.unmap();
        self.wire.connection.flush().map_err(Fault::of)
    }
}
