use pith_core::{AppCatalog, Recipient, StyleMemory};

use crate::personas::Style;
use crate::samples::Sample;

const FRIEND: &str = "priya";
const MANAGER: &str = "alicia";

const FRIEND_TEXT: &str = "Hey Priya, are you free tonight? we were thinking of grabbing pizza around eight, maybe that new place by the station. rohan said he might bring his cousin too so let me know how many seats to ask for. also dont forget the charger you borrowed lol";

const MANAGER_TEXT: &str = "Hello Alicia, thank you for your message. I have reviewed the revised proposal and the timeline looks acceptable to me. Could you please confirm the budget before the review on Thursday so that I can share the final figures with the finance team? I would be grateful for your guidance on the next steps.";

const CONTROL_TEXT: &str = "Hi team, quick update on the release. The new build is on staging and I would love your feedback before we ship it tomorrow. The only open item is the mobile layout, which still wraps badly on small screens.";

fn sample(name: &str, title: &'static str, text: &str) -> Sample {
    Sample {
        name: name.to_string(),
        title,
        text: text.to_string(),
        start: 12,
        corrections: false,
        suffix: "",
    }
}

pub fn samples() -> Vec<Sample> {
    vec![
        sample("tone-friend", "Priya (DM) - Acme - Slack", FRIEND_TEXT),
        sample("tone-manager", "Alicia (DM) - Acme - Slack", MANAGER_TEXT),
        sample("tone-control", "#design-team | Acme - Slack", CONTROL_TEXT),
    ]
}

pub fn memory() -> StyleMemory {
    let casual = Style::Persona("casual-en").memory();
    let formal = Style::Persona("formal-en").memory();
    let mut memory = StyleMemory::default();
    for (casual, formal) in casual.entries().iter().zip(formal.entries()) {
        memory.learn(
            casual.clone().to(Recipient::from_key(FRIEND)),
            &AppCatalog::EMPTY,
        );
        memory.learn(
            formal.clone().to(Recipient::from_key(MANAGER)),
            &AppCatalog::EMPTY,
        );
    }
    memory
}
