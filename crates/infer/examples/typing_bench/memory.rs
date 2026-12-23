use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use pith_core::{Embed, Memory, MemoryItem, MemoryKind};
use pith_infer::StaticEmbedder;

use crate::Group;
use crate::samples::Sample;

const DAY: u64 = 24 * 60 * 60;
const FILL_WORDS: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Words,
    Meaning,
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "off" => Ok(Self::Off),
            "words" => Ok(Self::Words),
            "meaning" => Ok(Self::Meaning),
            _ => Err(format!("unknown memory mode {name}")),
        }
    }
}

type Entry = (MemoryKind, &'static str, &'static str, &'static str, u64);

const RELEVANT: [Entry; 7] = [
    (
        MemoryKind::Wrote,
        "outlook",
        "Re: Offsite kickoff",
        "The offsite kickoff is on Thursday 14 March at 3 pm in Room B at Harbor House.",
        2,
    ),
    (
        MemoryKind::Saw,
        "notion",
        "Vendor contracts",
        "The Meridian contract renewal is due on 30 April and the annual fee is 18,500 euros.",
        9,
    ),
    (
        MemoryKind::Wrote,
        "gmail",
        "Re: Porto trip",
        "I booked the Hotel Almada in Porto for four nights from 12 June at 95 euros a night.",
        5,
    ),
    (
        MemoryKind::Wrote,
        "outlook",
        "Re: Lisbon trip",
        "Our Lisbon flight leaves very early on Monday morning, so set the alarm for five.",
        3,
    ),
    (
        MemoryKind::Wrote,
        "outlook",
        "Re: बैठक",
        "शुक्रवार की बैठक सुबह दस बजे कॉन्फ्रेंस रूम बी में होगी।",
        4,
    ),
    (
        MemoryKind::Wrote,
        "slack",
        "design-team",
        "Friday ki meeting subah 10 baje Room B mein hogi, agenda saath lana.",
        6,
    ),
    (
        MemoryKind::Wrote,
        "gmail",
        "Re: Invoice",
        "The invoice for the Orion project is 7,300 dollars and it is payable within twenty days.",
        11,
    ),
];

const DISTRACTORS: [Entry; 12] = [
    (
        MemoryKind::Wrote,
        "notes",
        "Notes",
        "Remember to book the venue for the offsite and send the agenda to the whole team before Friday.",
        1,
    ),
    (
        MemoryKind::Wrote,
        "slack",
        "engineering",
        "Please review the pull request before lunch and leave comments on the onboarding flow.",
        2,
    ),
    (
        MemoryKind::Wrote,
        "gmail",
        "Re: Sync",
        "I think we should move the weekly sync to Wednesday so the design team can join us.",
        4,
    ),
    (
        MemoryKind::Wrote,
        "gmail",
        "Re: Dinner",
        "Thanks for the invite, we would love to come for dinner on Saturday evening around eight.",
        7,
    ),
    (
        MemoryKind::Saw,
        "chrome",
        "Lisbon - Wikipedia",
        "Lisbon is the capital and largest city of Portugal, with an estimated population of 545,000 within its administrative limits.",
        3,
    ),
    (
        MemoryKind::Saw,
        "chrome",
        "Weather",
        "Tomorrow will be mostly cloudy with a high of fourteen degrees and a light breeze from the west.",
        1,
    ),
    (
        MemoryKind::Saw,
        "chrome",
        "Running shoes",
        "Free shipping on all orders over fifty dollars, with lightweight running shoes for long distances.",
        8,
    ),
    (
        MemoryKind::Saw,
        "spotify",
        "Focus playlist",
        "Deep focus playlist with calm instrumental tracks to help you concentrate while you work.",
        5,
    ),
    (
        MemoryKind::Wrote,
        "slack",
        "random",
        "Does anyone know where the good coffee machine is on the third floor of the new building?",
        12,
    ),
    (
        MemoryKind::Wrote,
        "gmail",
        "Re: Schedule",
        "I will be out of the office on Monday and Tuesday, so please send urgent things to Daniel.",
        13,
    ),
    (
        MemoryKind::Saw,
        "chrome",
        "Pricing",
        "The team plan costs nineteen dollars per month for each member and includes unlimited projects.",
        6,
    ),
    (
        MemoryKind::Wrote,
        "slack",
        "design-team",
        "The hero visuals look great, I would only make the headline a little bigger on mobile.",
        10,
    ),
];

const WORDS: [&str; 64] = [
    "team",
    "meeting",
    "friday",
    "budget",
    "report",
    "design",
    "review",
    "client",
    "update",
    "release",
    "plan",
    "weekly",
    "quarter",
    "agenda",
    "call",
    "lunch",
    "office",
    "travel",
    "ticket",
    "invoice",
    "contract",
    "sprint",
    "launch",
    "feedback",
    "draft",
    "slides",
    "notes",
    "email",
    "morning",
    "evening",
    "monday",
    "project",
    "deadline",
    "customer",
    "support",
    "backend",
    "mobile",
    "pricing",
    "hiring",
    "interview",
    "document",
    "folder",
    "access",
    "password",
    "calendar",
    "holiday",
    "weekend",
    "coffee",
    "venue",
    "catering",
    "flight",
    "hotel",
    "dinner",
    "table",
    "window",
    "garden",
    "music",
    "movie",
    "train",
    "market",
    "photo",
    "story",
    "season",
    "river",
];

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn item((kind, app, title, text, days): &Entry) -> MemoryItem {
    MemoryItem {
        kind: *kind,
        text: text.to_string(),
        app: app.to_string(),
        title: title.to_string(),
        full_title: String::new(),
        at: now() - days * DAY,
    }
}

pub fn found_in(prompt: &str) -> Vec<&'static str> {
    RELEVANT
        .iter()
        .chain(DISTRACTORS.iter())
        .map(|entry| entry.3)
        .filter(|text| prompt.contains(text))
        .collect()
}

fn filler(count: usize) -> Vec<MemoryItem> {
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize
    };
    (0..count)
        .map(|index| {
            let text: Vec<&str> = (0..FILL_WORDS)
                .map(|_| WORDS[next() % WORDS.len()])
                .collect();
            MemoryItem {
                kind: if index % 3 == 0 {
                    MemoryKind::Saw
                } else {
                    MemoryKind::Wrote
                },
                text: format!("{} {index}", text.join(" ")),
                app: ["gmail", "slack", "chrome", "notion"][index % 4].to_string(),
                title: format!("Thread {}", index % 37),
                full_title: String::new(),
                at: now() - (index as u64 % 29) * DAY,
            }
        })
        .collect()
}

pub fn store(mode: Mode, dir: Option<&Path>, fill: usize, relevant: bool) -> Memory {
    if mode == Mode::Off {
        return Memory::default();
    }
    let embedder: Option<Arc<dyn Embed>> = match (mode, dir) {
        (Mode::Meaning, Some(dir)) => Some(Arc::new(
            StaticEmbedder::load(dir).expect("meaning model folder"),
        )),
        (Mode::Meaning, None) => panic!("memory=meaning needs memory_model=<folder>"),
        _ => None,
    };
    let mut items: Vec<MemoryItem> = DISTRACTORS.iter().map(item).collect();
    if relevant {
        items.extend(RELEVANT.iter().map(item));
    }
    items.extend(filler(fill));
    let started = Instant::now();
    let memory = Memory::new(embedder).sync(&items);
    println!(
        "memory: {} items indexed in {:.0} ms (meaning search {})",
        memory.len(),
        started.elapsed().as_secs_f64() * 1e3,
        memory.has_embedder()
    );
    memory
}

const OFFSITE: &str = "Hi Priya, thanks for the agenda. Just a reminder that the offsite kickoff is on Thursday 14 March at 3 pm in Room B at Harbor House, so please arrive ten minutes early.";

const CONTRACT: &str = "Hi Elena, quick note on Meridian. The Meridian contract renewal is due on 30 April and the annual fee is 18,500 euros, so we should decide this week.";

const HOTEL: &str = "ok so i booked the hotel almada in porto for four nights from 12 june at 95 euros a night, will send the receipt later";

const SYNONYM: &str = "Heads up for next week. The trip begins at dawn on the first day of the week, so we all need to wake up at five.";

const HINDI: &str = "नमस्ते प्रिया, याद दिलाना चाहता हूँ कि शुक्रवार की बैठक सुबह दस बजे कॉन्फ्रेंस रूम बी में होगी, कृपया समय पर आइए।";

const HINGLISH: &str = "Hi Priya, reminder: Friday ki meeting subah 10 baje Room B mein hogi, agenda saath lana please.";

const INVOICE: &str = "Hi Marco, the invoice for the Orion project is 7,300 dollars and it is payable within twenty days, so please approve it by Monday.";

const LUNCH: &str = "Hey, are you free for lunch tomorrow? I was thinking about trying that new noodle place near the station, maybe around one o'clock if that works for you.";

const UPDATE: &str = "Quick note for everyone. The rehearsal went well and we agreed to open the doors an hour earlier, after one more round of cleaning in the main hall.";

const NEAR: &str = "I asked the design team whether the weekly sync could move, but Priya says the calendar is full until the end of the month, so we should keep the usual slot.";

const HINDI_NONE: &str =
    "आज दोपहर के खाने में क्या बनाना है, मुझे लगता है कि दाल चावल ठीक रहेगा और साथ में थोड़ा सलाद भी।";

const TRAVEL_NONE: &str = "Planning the holiday this summer. We would like to visit a few small towns by train, stay in simple hotels and spend most of the time walking along the river.";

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

pub fn group(name: &str) -> Group {
    if name.starts_with("memory-none") {
        Group::MemoryControl
    } else {
        Group::Memory
    }
}

pub fn samples() -> Vec<Sample> {
    vec![
        sample(
            "memory-offsite",
            "Re: Agenda - Gmail",
            OFFSITE,
            "Just a reminder",
        ),
        sample(
            "memory-contract",
            "Re: Meridian - Gmail",
            CONTRACT,
            "quick note",
        ),
        sample("memory-hotel", "#travel - Acme - Slack", HOTEL, "ok so i"),
        sample(
            "memory-invoice",
            "Re: Orion - Gmail",
            INVOICE,
            "the invoice",
        ),
        sample(
            "memory-synonym",
            "Next week - Gmail",
            SYNONYM,
            "The trip begins",
        ),
        sample("memory-hindi", "Re: बैठक - Gmail", HINDI, "याद"),
        sample(
            "memory-hinglish",
            "#design-team - Acme - Slack",
            HINGLISH,
            "reminder",
        ),
        sample(
            "memory-none-lunch",
            "Re: Lunch - Gmail",
            LUNCH,
            "I was thinking",
        ),
        sample(
            "memory-none-update",
            "#events - Acme - Slack",
            UPDATE,
            "The rehearsal",
        ),
        sample(
            "memory-none-near",
            "#design-team - Acme - Slack",
            NEAR,
            "but Priya",
        ),
        sample(
            "memory-none-travel",
            "Summer - Gmail",
            TRAVEL_NONE,
            "We would like",
        ),
        sample("memory-none-hindi", "Re: खाना - Gmail", HINDI_NONE, "मुझे"),
    ]
}
