use std::str::FromStr;
use std::time::Instant;

use pith_core::{Config, Glimpse, Recent};

use crate::samples::Sample;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corpus {
    #[default]
    Off,
    On,
    Noise,
}

impl FromStr for Corpus {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "off" => Ok(Self::Off),
            "on" => Ok(Self::On),
            "noise" => Ok(Self::Noise),
            _ => Err(format!("unknown recent mode {name}")),
        }
    }
}

type Window = (&'static str, &'static str, &'static str);

const RELEVANT: [Window; 5] = [
    (
        "chrome",
        "Calendar - Google Calendar - Google Chrome",
        "Offsite kickoff, Thursday 14 March, 3:00 pm to 4:30 pm, Room B, Harbor House.\nDentist appointment, Friday 15 March, 9:00 am.\nQuarterly budget review, Tuesday 19 March, 2:00 pm, Zoom.",
    ),
    (
        "outlook",
        "Quote: catering for the offsite - Outlook",
        "Hi, thanks for your enquiry. Harbor Catering can serve thirty people for a total of $4,200 including drinks and delivery. The quote is valid until 8 March. Please reply to confirm and we will send the invoice.",
    ),
    (
        "chrome",
        "Flights - Google Chrome",
        "Flight LH 402 from Berlin to Lisbon departs Monday 3 June at 8:45 am and arrives at 11:10 am. Baggage allowance is 23 kg. Please arrive at the airport two hours early.",
    ),
    (
        "slack",
        "#design-team - Acme - Slack",
        "Dana: the hero visuals are approved, I will upload the final export on Wednesday.\nMarco: copy deck v3 is in the shared folder, but the pricing table still needs legal review.",
    ),
    (
        "notion",
        "Hiring plan - Notion",
        "Backend engineer interview with Elena Marchetti is scheduled for Wednesday 6 March at 11 am. The salary band for the role is 95 to 110 thousand euros.",
    ),
];

const DISTRACTORS: [Window; 4] = [
    (
        "chrome",
        "Lisbon - Wikipedia - Google Chrome",
        "Lisbon is the capital and largest city of Portugal, with an estimated population of 545,000 within its administrative limits. It is one of the oldest cities in Western Europe, predating other modern European capitals by centuries.",
    ),
    (
        "chrome",
        "Weather - Google Chrome",
        "Tomorrow will be mostly cloudy with a high of fourteen degrees and a light breeze from the west. Rain is expected late in the evening and through the night.",
    ),
    (
        "chrome",
        "Running shoes - Online Store - Google Chrome",
        "Free shipping on all orders over fifty dollars. Lightweight running shoes with extra cushioning for long distances and a breathable mesh upper that keeps your feet cool.",
    ),
    (
        "spotify",
        "Focus playlist - Spotify",
        "Deep focus playlist with calm instrumental tracks to help you concentrate while you work. Updated every week with new ambient and piano music.",
    ),
];

pub fn store(corpus: Corpus, config: &Config) -> Recent {
    let mut recent = Recent::default();
    let windows: Vec<Window> = match corpus {
        Corpus::Off => Vec::new(),
        Corpus::On => RELEVANT.into_iter().chain(DISTRACTORS).collect(),
        Corpus::Noise => DISTRACTORS.to_vec(),
    };
    for (app, title, text) in windows {
        recent.see(
            Glimpse {
                app: app.into(),
                title: title.into(),
                text: text.into(),
                at: Instant::now(),
                window: 0,
            },
            config,
        );
    }
    recent
}

const OFFSITE: &str = "Hi Priya, thanks for checking in. The offsite kickoff is on Thursday 14 March at 3 pm in Room B at Harbor House, so please bring the agenda with you. See you there and thanks again for organising it.";

const CATERING: &str = "Hi Marco, the catering quote came in at $4,200 for thirty people including drinks and delivery, and it is valid until 8 March. Let's confirm it today so Harbor Catering can send the invoice this week.";

const FLIGHT: &str = "Hi Dana, my flight to Lisbon departs Monday 3 June at 8:45 am and lands at 11:10 am, so I can join the call after lunch. I only have one bag of 23 kg, so no need to wait for me at baggage claim.";

const INTERVIEW: &str = "Hi Elena, your interview for the backend role is scheduled for Wednesday 6 March at 11 am, and the salary band for the position is 95 to 110 thousand euros. Let me know if that works for you.";

const SLACK_UPDATE: &str = "ok so the hero visuals are approved and dana will upload the final export on wednesday. marco says copy deck v3 is in the shared folder, but the pricing table still needs legal review lol";

const UNRELATED: &str = "Hey, are you free for lunch tomorrow? I was thinking about trying that new noodle place near the station, maybe around one o'clock if that works for you. Let me know and I will book a table.";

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
        sample("recall-offsite", "Re: Offsite kickoff - Gmail", OFFSITE),
        sample("recall-catering", "Re: Catering quote - Gmail", CATERING),
        sample("recall-flight", "Re: Lisbon call - Gmail", FLIGHT),
        sample("recall-interview", "Re: Interview - Gmail", INTERVIEW),
        sample("recall-slack", "#design-team - Acme - Slack", SLACK_UPDATE),
        sample("recall-none", "Re: Lunch - Gmail", UNRELATED),
    ]
}
