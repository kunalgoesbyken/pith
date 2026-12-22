use pith_core::{Length, MAX_GHOST_OPACITY, Setting, Suggestions, TabAccepts, TriggerMode};

use pith_infer::speech_bytes;

use super::super::action::Action;
use super::super::layout::{Item, Row, Sample, Sheet, Voice};
use super::super::model::Model;
use super::super::{DictationView, UiEvent};
use super::{choice, notice, switch};
use crate::ui::Tone;
use crate::ui::number;

const MEGABYTE: u64 = 1_000_000;

fn frequency_label(level: Suggestions) -> &'static str {
    match level {
        Suggestions::Fewer => "Fewer",
        Suggestions::Normal => "Normal",
        Suggestions::More => "More",
    }
}

fn length_label(length: Length) -> &'static str {
    match length {
        Length::Short => "Short",
        Length::Normal => "Normal",
        Length::Long => "Long",
    }
}

fn trigger_label(mode: TriggerMode) -> &'static str {
    match mode {
        TriggerMode::Auto => "As I type",
        TriggerMode::Manual => "Only when I ask",
    }
}

fn tab_label(span: TabAccepts) -> &'static str {
    match span {
        TabAccepts::Phrase => "A phrase",
        TabAccepts::All => "Everything",
    }
}

fn suggestion_rows(model: &Model) -> Vec<Row> {
    let config = &model.config;
    let triggers = choice(
        [TriggerMode::Auto, TriggerMode::Manual]
            .map(|mode| (trigger_label(mode).to_string(), mode)),
        Some(config.trigger_mode),
        Setting::TriggerMode,
    );
    let frequency = choice(
        Suggestions::ALL.map(|level| (frequency_label(level).to_string(), level)),
        Suggestions::of(config),
        Setting::Suggestions,
    );
    let length = choice(
        Length::ALL.map(|length| (length_label(length).to_string(), length)),
        Length::of(config),
        Setting::Length,
    );
    let tab = choice(
        [TabAccepts::Phrase, TabAccepts::All].map(|span| (tab_label(span).to_string(), span)),
        Some(config.tab_accepts),
        Setting::TabAccepts,
    );
    vec![
        Row::titled("Turn Pith on")
            .caption("Turn off to stop every suggestion, including Suggest now.")
            .control(switch("Turn Pith on", config.enabled, Setting::Enabled)),
        Row::titled("When to suggest")
            .caption("Ask with your Suggest now shortcut.")
            .segments(triggers),
        Row::titled("How often")
            .caption("More shows suggestions sooner.")
            .segments(frequency),
        Row::titled("Suggestion length")
            .caption("How many words each suggestion can have.")
            .segments(length),
        Row::titled("Tab keeps")
            .caption("A phrase ends at a comma or full stop.")
            .segments(tab),
    ]
}

fn writing_rows(model: &Model) -> Vec<Row> {
    let config = &model.config;
    vec![
        Row::titled("Fix typos")
            .caption("Offer the right spelling after a misspelled word.")
            .control(switch("Fix typos", config.typo_fix, Setting::TypoFix)),
        Row::titled("Write out rough notes")
            .caption("Press the suggestion key on a line of shorthand like \"mtg tmrw 3pm ok?\" to offer it written out. Tab replaces the line.")
            .control(switch(
                "Write out rough notes",
                config.expand_notes,
                Setting::ExpandNotes,
            )),
        Row::titled("Add a space after I keep a word")
            .caption("Saves a keystroke.")
            .control(switch(
                "Add a space after I keep a word",
                config.smart_space,
                Setting::SmartSpace,
            )),
        Row::titled("Pause after I ignore suggestions")
            .caption("Stops suggesting in an app you keep ignoring.")
            .control(switch(
                "Pause after I ignore suggestions",
                config.auto_pause_on(),
                Setting::AutoPause,
            )),
    ]
}

fn skipped_rows(model: &Model) -> Vec<Row> {
    model
        .config
        .typo_skip_words
        .iter()
        .map(|word| {
            Row::titled(word)
                .caption("Pith does not offer to fix this word.")
                .control(
                    Item::button(
                        "Forget",
                        Tone::Standard,
                        Action::Apply(Setting::TypoUnskip(word.clone())),
                    )
                    .named(&format!("Forget {word}")),
                )
        })
        .collect()
}

fn percent(opacity: u8) -> String {
    format!("{}%", number(u64::from(opacity)))
}

fn ghost_rows(model: &Model) -> Vec<Row> {
    let opacity = model.opacity();
    vec![
        Row::titled("Ghost text opacity")
            .caption("Make suggestions fainter or clearer. Pith keeps them readable, so the bar starts where they would get too faint.")
            .control(Item::slider(
                "Ghost text opacity",
                (
                    i32::from(opacity),
                    i32::from(model.opacity_floor()),
                    i32::from(MAX_GHOST_OPACITY),
                ),
                Action::None,
            ))
            .value(&percent(opacity)),
        Row::sample(Sample {
            typed: "Thanks for the update. I will send the files".to_string(),
            ghost: " over by Friday afternoon.".to_string(),
            opacity,
        }),
    ]
}

fn system_rows(model: &Model) -> Vec<Row> {
    let on = model.overview.start_with_windows;
    let toggle = Item::toggle(
        "Start with Windows",
        on,
        Action::Emit(UiEvent::StartWithWindows(!on)),
    );
    vec![
        Row::titled("Start with Windows")
            .caption("Open Pith in the tray when you sign in.")
            .control(toggle),
        Row::titled("Check for updates daily")
            .caption("Asks GitHub once a day. The installed app applies an update when you restart; other copies show a notice.")
            .control(switch(
                "Check for updates daily",
                model.config.check_updates,
                Setting::CheckUpdates,
            )),
    ]
}

fn dictation_caption() -> String {
    format!(
        "Hold the dictation key, speak, and let go: the words appear at the caret. English only, on this PC. Downloads a {} MB speech model once. The microphone is on only while you hold the key, and the sound is never saved.",
        (speech_bytes() + MEGABYTE / 2) / MEGABYTE
    )
}

fn dictation_status(model: &Model) -> Row {
    match &model.overview.dictation {
        DictationView::Off => Row::titled("Getting ready"),
        DictationView::Downloading(transfer) => {
            Row::titled("Downloading the speech model").caption(&transfer.describe())
        }
        DictationView::Loading => Row::titled("Loading the speech model"),
        DictationView::Ready => {
            let key = model.config.dictate_key.map_or(
                "Add a dictation key on the Shortcuts page.".to_string(),
                |key| format!("Hold {} and speak.", key.label()),
            );
            Row::titled("Dictation is on").caption(&key)
        }
        DictationView::KeyInUse => {
            let key = model
                .config
                .dictate_key
                .map_or(String::new(), |key| key.label());
            Row::titled("The dictation key is in use").voiced(
                &format!(
                    "Another program is using {key}, so holding it does nothing here. Pick another key on the Shortcuts page."
                ),
                Voice::Alert,
            )
        }
        DictationView::Failed(reason) => Row::titled("The speech model is not ready")
            .voiced(reason, Voice::Alert)
            .control(Item::button(
                "Retry",
                Tone::Primary,
                Action::Emit(UiEvent::RetryDictation),
            )),
    }
}

fn dictation_rows(model: &Model) -> Vec<Row> {
    let mut rows = vec![
        Row::titled("Dictate with my voice")
            .caption(&dictation_caption())
            .control(switch(
                "Dictate with my voice",
                model.config.dictation,
                Setting::Dictation,
            )),
    ];
    if model.config.dictation {
        rows.push(dictation_status(model));
    }
    rows
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    sheet.heading("Suggestions");
    sheet.list(suggestion_rows(model));
    notice(model, sheet);
    sheet.heading("Writing");
    sheet.list(writing_rows(model));
    let skipped = skipped_rows(model);
    if !skipped.is_empty() {
        sheet.heading("Words Pith leaves alone");
        sheet.list(skipped);
    }
    sheet.heading("Ghost text");
    sheet.list(ghost_rows(model));
    sheet.heading("Dictation");
    sheet.list(dictation_rows(model));
    sheet.heading("System");
    sheet.list(system_rows(model));
}
