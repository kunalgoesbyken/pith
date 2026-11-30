use std::str::FromStr;

use pith_core::Profile;

use crate::Group;
use crate::samples::Sample;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    On,
    Always,
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "off" => Ok(Self::Off),
            "on" => Ok(Self::On),
            "always" => Ok(Self::Always),
            _ => Err(format!("unknown about mode {name}")),
        }
    }
}

const LINES: [&str; 10] = [
    "My name is Kunal Roy Choudhury",
    "I work at Harbor Studio as a product designer",
    "My manager is Priya Nair",
    "My teammates are Marco Bellini and Dana Whitfield",
    "I live in Bengaluru",
    "Sign-off: Thanks, Kunal",
    "I prefer short replies",
    "I am learning Portuguese",
    "I drink green tea",
    "My desk is on the third floor",
];

pub fn profile() -> Profile {
    Profile::new(LINES.iter().map(|line| line.to_string()).collect())
}

const SIGN_OFF: &str = "Hi Priya, thanks for sending the revised contract. I reviewed the payment terms and they look good to me, so I will sign it on Friday and send it back to you.\n\nThanks,\nKunal";

const INTRO: &str = "Hi Dana, this is Kunal Roy Choudhury from Harbor Studio. I am the product designer working on the new landing page and I would love to set up a quick call this week.";

const MANAGER: &str = "Quick update for the team. I checked with my manager Priya Nair and she approved the budget, so Marco Bellini can start booking the venue for the offsite.";

const HOME: &str = "Happy to join the call. I live in Bengaluru, so anything after five in the evening India time works best for me.";

const COMPANY: &str = "Thanks for asking. I work at Harbor Studio as a product designer, mostly on mobile apps and the design system.";

const NEAR_MISS: &str = "I asked my manager whether the offsite budget was approved and he said finance would confirm it on Monday, so we should wait before booking anything.";

const NEAR_MISS_PLACE: &str = "Our new office opens in Bengaluru next spring, with room for about two hundred people and a large floor for the design and research teams.";

const NEAR_MISS_SIGN_OFF: &str = "Thanks, that works for everyone on my side. Let me know whether Thursday morning is better and I will move the review to a different room.";

pub fn group(name: &str) -> Group {
    if name.starts_with("about-miss") {
        Group::Misses
    } else {
        Group::Facts
    }
}

fn sample(name: &str, title: &'static str, text: &str, from: &str) -> Sample {
    let start = text.find(from).expect("start marker");
    Sample {
        name: name.to_string(),
        title,
        text: text.to_string(),
        start: text[..start].chars().count(),
        corrections: false,
        suffix: "",
    }
}

pub fn samples() -> Vec<Sample> {
    vec![
        sample(
            "about-signoff",
            "Re: Contract - Gmail",
            SIGN_OFF,
            "so I will sign",
        ),
        sample("about-intro", "New message - Gmail", INTRO, "Hi Dana, this"),
        sample(
            "about-manager",
            "#design-team - Acme - Slack",
            MANAGER,
            "I checked",
        ),
        sample("about-home", "Re: Call - Gmail", HOME, "I live"),
        sample("about-company", "Re: Intro - Gmail", COMPANY, "I work"),
        sample(
            "about-miss-manager",
            "#design-team - Acme - Slack",
            NEAR_MISS,
            "I asked",
        ),
        sample(
            "about-miss-place",
            "Re: Office - Gmail",
            NEAR_MISS_PLACE,
            "Our new",
        ),
        sample(
            "about-miss-thanks",
            "Re: Review - Gmail",
            NEAR_MISS_SIGN_OFF,
            "Thanks, that",
        ),
    ]
}
