#![cfg(target_os = "linux")]

mod accessibility;
mod apps;
mod bounded;
mod error;
mod host;
mod run;
mod x11;

pub use accessibility::Consent;
pub use apps::APPS;
pub use host::{Autostart, hardware, on_wayland, os_name, single_instance};
pub use pith_shell::{Inbound, Inbox, InsertPolicy, Start};
pub use run::{Options, RunError, run};

#[cfg(feature = "e2e")]
pub use accessibility::Reader;
#[cfg(feature = "e2e")]
pub use pith_shell::{Held, Presenter, Quit, Reading, Report};
#[cfg(feature = "e2e")]
pub use x11::{Desktop, Display, overlay};
