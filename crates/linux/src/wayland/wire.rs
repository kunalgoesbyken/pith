use std::sync::{Arc, Mutex, PoisonError};

use pith_core::{BASE_DPI, Point, Rect, Scale};
use pith_shell::{Fault, Global, Inbound, Inbox, Monitor, Monitors, Requirement, nearest};
use rustix::event::{PollFd, PollFlags, poll};
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_manager_v1::ZxdgOutputManagerV1;
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_v1::{self, ZxdgOutputV1};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, ZwlrLayerSurfaceV1,
};

use super::layer::Gate;

const OUTPUT_VERSION: u32 = 4;

const LAYER_SHELL: &str = "zwlr_layer_shell_v1";

const REQUIREMENTS: [Requirement; 5] = [
    Requirement {
        interface: "wl_compositor",
        version: 4,
        purpose: "create the overlay surface",
    },
    Requirement {
        interface: "wl_shm",
        version: 1,
        purpose: "draw the overlay",
    },
    Requirement {
        interface: "wl_seat",
        version: 1,
        purpose: "send keys back to the focused app",
    },
    Requirement {
        interface: LAYER_SHELL,
        version: 1,
        purpose: "draw above other windows",
    },
    Requirement {
        interface: "zxdg_output_manager_v1",
        version: 1,
        purpose: "place the overlay on the right screen",
    },
];

pub fn requirements(layered: bool) -> Vec<Requirement> {
    REQUIREMENTS
        .into_iter()
        .filter(|need| layered || need.interface != LAYER_SHELL)
        .collect()
}

#[derive(Clone)]
struct Output {
    name: u32,
    proxy: WlOutput,
    area: Rect,
}

type Outputs = Arc<Mutex<Vec<Output>>>;

fn locked(outputs: &Outputs) -> std::sync::MutexGuard<'_, Vec<Output>> {
    outputs.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct State {
    outputs: Outputs,
    manager: ZxdgOutputManagerV1,
}

impl State {
    fn add_output(&self, registry: &WlRegistry, qh: &QueueHandle<Self>, name: u32, version: u32) {
        let proxy = registry.bind::<WlOutput, _, _>(name, version.min(OUTPUT_VERSION), qh, ());
        self.manager.get_xdg_output(&proxy, qh, name);
        locked(&self.outputs).push(Output {
            name,
            proxy,
            area: Rect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            },
        });
    }

    fn remove_output(&self, name: u32) {
        locked(&self.outputs).retain(|output| output.name != name);
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlOutput::interface().name => {
                state.add_output(registry, qh, name, version);
            }
            wl_registry::Event::GlobalRemove { name } => state.remove_output(name),
            _ => {}
        }
    }
}

impl Dispatch<ZxdgOutputV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut outputs = locked(&state.outputs);
        let Some(output) = outputs.iter_mut().find(|output| output.name == *name) else {
            return;
        };
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => {
                output.area.x = x;
                output.area.y = y;
            }
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                output.area.width = width;
                output.area.height = height;
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, Arc<Gate>> for State {
    fn event(
        _: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        gate: &Arc<Gate>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                gate.open();
            }
            zwlr_layer_surface_v1::Event::Closed => gate.close(),
            _ => {}
        }
    }
}

delegate_noop!(State: WlCompositor);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: WlRegion);
delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore WlOutput);
delegate_noop!(State: ZwlrLayerShellV1);
delegate_noop!(State: ZxdgOutputManagerV1);
delegate_noop!(State: ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ZwpVirtualKeyboardV1);

struct Listing;

impl Dispatch<WlRegistry, GlobalListContents> for Listing {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

pub fn globals() -> Result<Vec<Global>, String> {
    let connection = Connection::connect_to_env().map_err(|error| format!("{error}"))?;
    let (list, _queue) =
        registry_queue_init::<Listing>(&connection).map_err(|error| format!("{error}"))?;
    Ok(list.contents().with_list(|globals| {
        globals
            .iter()
            .map(|global| Global {
                interface: global.interface.clone(),
                version: global.version,
            })
            .collect()
    }))
}

pub struct Wire {
    pub connection: Connection,
    pub qh: QueueHandle<State>,
    pub compositor: WlCompositor,
    pub shm: WlShm,
    pub layer_shell: Option<ZwlrLayerShellV1>,
    pub seat: WlSeat,
    pub keyboards: Option<ZwpVirtualKeyboardManagerV1>,
    outputs: Outputs,
}

fn wait_readable(queue: &EventQueue<State>) -> Result<(), WaylandError> {
    queue.flush()?;
    let Some(guard) = queue.prepare_read() else {
        return Ok(());
    };
    {
        let fd = guard.connection_fd();
        let mut waiting = [PollFd::new(&fd, PollFlags::IN)];
        let _ = poll(&mut waiting, None);
    }
    match guard.read() {
        Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Ok(()),
    }
}

fn pump(mut queue: EventQueue<State>, mut state: State) -> String {
    loop {
        if let Err(error) = queue.dispatch_pending(&mut state) {
            return error.to_string();
        }
        if let Err(error) = wait_readable(&queue) {
            return error.to_string();
        }
    }
}

fn bind<I>(
    list: &GlobalList,
    qh: &QueueHandle<State>,
    versions: std::ops::RangeInclusive<u32>,
) -> Result<I, String>
where
    I: Proxy + 'static,
    State: Dispatch<I, ()>,
{
    list.bind::<I, _, _>(qh, versions, ())
        .map_err(|error| format!("{}: {error}", I::interface().name))
}

impl Wire {
    pub fn connect(inbox: Inbox) -> Result<Arc<Self>, String> {
        let connection = Connection::connect_to_env().map_err(|error| format!("{error}"))?;
        let (list, mut queue) =
            registry_queue_init::<State>(&connection).map_err(|error| format!("{error}"))?;
        let qh = queue.handle();
        let outputs = Outputs::default();
        let mut state = State {
            outputs: outputs.clone(),
            manager: bind(&list, &qh, 1..=3)?,
        };
        let present: Vec<(u32, u32)> = list.contents().with_list(|globals| {
            globals
                .iter()
                .filter(|global| global.interface == WlOutput::interface().name)
                .map(|global| (global.name, global.version))
                .collect()
        });
        for (name, version) in present {
            state.add_output(list.registry(), &qh, name, version);
        }
        let wire = Arc::new(Self {
            connection: connection.clone(),
            qh: qh.clone(),
            compositor: bind(&list, &qh, 4..=6)?,
            shm: bind(&list, &qh, 1..=1)?,
            layer_shell: bind(&list, &qh, 1..=4).ok(),
            seat: bind(&list, &qh, 1..=9)?,
            keyboards: bind(&list, &qh, 1..=1).ok(),
            outputs,
        });
        for _ in 0..2 {
            queue
                .roundtrip(&mut state)
                .map_err(|error| error.to_string())?;
        }
        std::thread::Builder::new()
            .name("pith-wayland".into())
            .spawn(move || {
                let reason = pump(queue, state);
                inbox.post(Inbound::Failed(Fault::new(format!(
                    "the wayland connection closed: {reason}"
                ))));
            })
            .map_err(|error| error.to_string())?;
        Ok(wire)
    }

    pub fn monitors(&self) -> Screens {
        Screens(self.outputs.clone())
    }

    pub fn output_at(&self, at: Point) -> Option<(WlOutput, Rect)> {
        let outputs = locked(&self.outputs);
        let found = outputs
            .iter()
            .find(|output| {
                at.x >= output.area.x
                    && at.y >= output.area.y
                    && at.x < output.area.x + output.area.width
                    && at.y < output.area.y + output.area.height
            })
            .or_else(|| outputs.first())?;
        Some((found.proxy.clone(), found.area))
    }
}

#[derive(Clone)]
pub struct Screens(Outputs);

impl Monitors for Screens {
    fn compositing(&self) -> bool {
        true
    }

    fn work_areas(&self) -> Vec<Rect> {
        locked(&self.0).iter().map(|output| output.area).collect()
    }

    fn nearest(&self, target: Rect) -> Option<Monitor> {
        nearest(
            locked(&self.0).iter().map(|output| Monitor {
                work: output.area,
                scale: Scale(BASE_DPI),
            }),
            target,
        )
    }
}
