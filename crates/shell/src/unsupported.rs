use pith_core::{Config, log};

type Setting = (&'static str, fn(&Config) -> bool);

const WINDOWS_ONLY: &[Setting] = &[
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

pub fn unsupported_notice(config: &Config, platform: &str) -> Option<String> {
    let names: Vec<&str> = WINDOWS_ONLY
        .iter()
        .filter(|(_, is_on)| is_on(config))
        .map(|(name, _)| *name)
        .collect();
    if names.is_empty() {
        return None;
    }
    let text = format!(
        "These settings do nothing on {platform} yet: {}.",
        names.join(", ")
    );
    log(&text);
    Some(text)
}
