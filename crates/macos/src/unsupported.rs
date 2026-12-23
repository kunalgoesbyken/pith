use pith_core::{Config, log};

type Setting = (&'static str, fn(&Config) -> bool);

const NOT_ON_MACOS: &[Setting] = &[
    ("dictation", |config| config.dictation),
    ("ask", |config| config.ask),
    ("recent_work", |config| config.recent_work),
    ("about_you", |config| config.about_you),
    ("long_memory", |config| config.long_memory),
    ("memory_meaning", |config| config.memory_meaning),
    ("fact_check", |config| config.fact_check),
    ("source_calendar", |config| config.source_calendar),
    ("source_outlook", |config| config.source_outlook),
    ("source_thunderbird", |config| config.source_thunderbird),
    ("waiting", |config| config.waiting),
];

pub(crate) fn turned_on(config: &Config) -> Vec<&'static str> {
    NOT_ON_MACOS
        .iter()
        .filter(|(_, is_on)| is_on(config))
        .map(|(name, _)| *name)
        .collect()
}

pub(crate) fn notice(config: &Config) -> Option<String> {
    let names = turned_on(config);
    if names.is_empty() {
        return None;
    }
    let text = format!(
        "These settings do nothing on macOS yet: {}.",
        names.join(", ")
    );
    log(&text);
    Some(text)
}
