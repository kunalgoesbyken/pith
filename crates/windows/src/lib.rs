#![cfg(windows)]

mod apps;
mod ask;
mod control;
mod field;
mod host;
mod input;
mod onboarding;
mod overlay;
mod run;
mod settings;
mod sources;
mod tray;
mod ui;
mod voice;

pub use apps::APPS;
pub use control::{hand_over, reveal_running_instance};
#[doc(hidden)]
pub use field::faults::Faults;
pub use field::reader::{Reader, SnapshotCallback, Source};
pub use host::erase::erase_data_folder;
pub use host::hardware::hardware;
pub use host::registry::{
    BACKGROUND_FLAG, RESTARTED_FLAG, forget_start_with_windows_under, refresh_start_with_windows,
};
pub use host::rival::Rival;
pub use host::shortcut::ensure_start_menu_shortcut;
pub use host::single::{single_instance, wait_for_instance};
pub use host::vault::DpapiVault;
#[cfg(feature = "testing")]
pub use input::clipboard::{Opened, fail_next_offer};
pub use input::clipboard::{Trigger, paste, paste_reporting};
pub use input::keys::KeyAction;
pub use onboarding::{
    Controls, Event as OnboardingEvent, Onboarding, Outcome, Step as OnboardingStep,
};
pub use overlay::{INDICATOR_CLASS, OVERLAY_CLASS};
#[cfg(feature = "testing")]
#[doc(hidden)]
pub use overlay::{Picture, Sample, preview};
pub use run::{Inbound, Inbox, InsertMode, Options, Start, run};
#[cfg(feature = "testing")]
#[doc(hidden)]
pub use settings::Page;
pub use settings::{
    AboutView, DictationView, MeaningView, MemoryLine, MemoryView, ModelsView, Overview,
    PersonLine, SettingsWindow, SourceLine, SourcesView, StatsView, StyleLine, UiEvent,
};
pub use sources::{Gateway, Live};
#[cfg(feature = "testing")]
#[doc(hidden)]
pub use sources::{com_selftest, outlook_restrict_text, zone as system_zone};
pub use ui::brand;
#[doc(hidden)]
pub use ui::{Taskbar, force_dark_theme, release_resources};
pub use voice::AudioInput;
