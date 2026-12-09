#![cfg(windows)]

mod apps;
mod ask;
mod control;
mod experiment;
mod field;
mod input;
mod onboarding;
mod overlay;
mod run;
mod settings;
mod sources;
mod system;
mod text;
mod tray;
mod ui;
mod voice;

pub use apps::APPS;
pub use control::reveal_running_instance;
#[doc(hidden)]
pub use field::faults::Faults;
pub use field::reader::{Reader, SnapshotCallback, Source};
pub use input::clipboard::{Trigger, fail_next_offer, paste, paste_reporting};
pub use input::keys::KeyAction;
pub use onboarding::{
    Controls, Event as OnboardingEvent, Onboarding, Outcome, Step as OnboardingStep,
};
pub use overlay::{INDICATOR_CLASS, OVERLAY_CLASS};
#[doc(hidden)]
pub use overlay::{Picture, Sample, preview};
pub use run::{Inbound, Inbox, InsertMode, Options, Start, run};
#[doc(hidden)]
pub use settings::Page;
pub use settings::{
    AboutView, DictationView, MeaningView, MemoryLine, MemoryView, ModelsView, Overview,
    PersonLine, SettingsWindow, SourceLine, SourcesView, StatsView, StyleLine, UiEvent,
};
#[doc(hidden)]
pub use sources::{Gateway, Live, com_selftest, outlook_restrict_text, zone as system_zone};
pub use system::hardware::hardware;
pub use system::instance::single_instance;
pub use system::registry::{
    BACKGROUND_FLAG, forget_start_with_windows_under, refresh_start_with_windows,
    set_start_with_windows,
};
pub use system::rival::Rival;
pub use system::shell::open_path;
pub use system::shortcut::ensure_start_menu_shortcut;
pub use system::vault::DpapiVault;
pub use ui::brand;
#[doc(hidden)]
pub use ui::{Taskbar, force_dark_theme, release_resources};
pub use voice::AudioInput;
