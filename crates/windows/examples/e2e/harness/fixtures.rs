use pith_core::{Config, TabAccepts};
use pith_windows::APPS;

pub(crate) fn rig_config() -> Config {
    Config {
        min_first_word_logprob: f32::NEG_INFINITY,
        min_word_end_logprob: f32::NEG_INFINITY,
        min_continue_logprob: f32::NEG_INFINITY,
        tab_accepts: TabAccepts::All,
        ..Config::with_apps(&APPS)
    }
}

pub(crate) const PROSE: [&str; 6] = [
    "Hi Sarah, thanks for sending the revised contract. I reviewed the payment terms and they look",
    "Quick update on the landing page: the new hero section is live on staging and I would love your",
    "Please let me know if you have any",
    "Thanks again for the quick turnaround on the budget review, we should schedule the follow up for",
    "The release notes are ready and I just need someone to double check the migration steps before",
    "Could you send me the latest version of the proposal so that I can share it with the",
];
