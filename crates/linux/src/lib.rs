#![cfg(target_os = "linux")]

mod accessibility;
mod apps;
mod backend;
mod bounded;
#[cfg(feature = "e2e")]
mod e2e;
mod error;
mod host;
mod run;
mod wayland;
mod x11;

pub use accessibility::Consent;
pub use apps::APPS;
pub use host::{Autostart, hardware, on_wayland, os_name, single_instance};
pub use pith_shell::{Inbound, Inbox, InsertPolicy, Start};
pub use run::{Options, RunError, install_gnome_extension, run, unsupported_session};

#[cfg(feature = "e2e")]
pub use accessibility::Reader;
#[cfg(feature = "e2e")]
pub use e2e::{capture, presenter, sources};
#[cfg(feature = "e2e")]
pub use pith_shell::{Held, Presenter, Quit, Reading, Report, Verdict};
