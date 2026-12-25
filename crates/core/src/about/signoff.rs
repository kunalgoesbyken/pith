use std::collections::{HashMap, HashSet};

use crate::context::typed::TypedRun;
use crate::recent::may_keep;
use crate::{Config, FieldSnapshot};

const CLOSINGS: &[&str] = &[
    "thanks",
    "thank you",
    "thanks again",
    "many thanks",
    "thanks and regards",
    "thanks a lot",
    "thank you very much",
    "best",
    "best regards",
    "with best regards",
    "kind regards",
    "warm regards",
    "regards",
    "with regards",
    "best wishes",
    "all the best",
    "with thanks",
    "cheers",
    "sincerely",
    "yours sincerely",
    "yours faithfully",
    "yours truly",
    "respectfully",
    "cordially",
    "take care",
    "talk soon",
    "danke",
    "viele gr\u{fc}\u{df}e",
    "liebe gr\u{fc}\u{df}e",
    "beste gr\u{fc}\u{df}e",
    "freundliche gr\u{fc}\u{df}e",
    "gracias",
    "saludos",
    "un saludo",
    "atentamente",
    "un abrazo",
    "merci",
    "cordialement",
    "bien cordialement",
    "cordiali saluti",
    "atenciosamente",
    "met vriendelijke groet",
];
const LEADS: [&str; 3] = ["sign-off:", "sign off:", "i sign off with"];
const LABEL: &str = "Sign-off: ";
const QUOTES: [char; 4] = ['"', '\'', '\u{201c}', '\u{201d}'];
const MAX_NAME_WORDS: usize = 3;
const MAX_NAME_CHARS: usize = 40;
const NAME_JOINERS: [char; 4] = ['.', '-', '\'', '\u{2019}'];
const STOP: char = '.';
const MIN_STOPPED_WORD_CHARS: usize = 2;
const TYPED_TAIL_CHARS: usize = 200;
const NOTICE_AFTER: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignOff {
    pub closing: String,
    pub name: String,
}

fn is_closing(text: &str) -> bool {
    let folded = text.to_lowercase();
    CLOSINGS.contains(&folded.as_str())
}

fn is_name(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    !words.is_empty()
        && words.len() <= MAX_NAME_WORDS
        && text.chars().count() <= MAX_NAME_CHARS
        && words.iter().all(|word| is_name_word(word))
}

fn is_name_word(word: &str) -> bool {
    let mut chars = word.chars();
    chars
        .next()
        .is_some_and(|first| first.is_alphabetic() && !first.is_lowercase())
        && chars.all(|c| c.is_alphabetic() || NAME_JOINERS.contains(&c))
}

fn without_stop(name: &str) -> &str {
    let bare = name.trim_end_matches(STOP);
    let last = bare.split_whitespace().next_back().unwrap_or_default();
    let sentence_end = !last.contains(STOP) && last.chars().count() >= MIN_STOPPED_WORD_CHARS;
    if sentence_end { bare } else { name }
}

fn closing_line(line: &str) -> Option<&str> {
    let closing = line.trim().strip_suffix(',')?.trim();
    is_closing(closing).then_some(closing)
}

impl SignOff {
    pub fn new(closing: &str, name: &str) -> Option<Self> {
        let name = without_stop(name);
        (is_closing(closing) && is_name(name)).then(|| Self {
            closing: closing.to_string(),
            name: name.to_string(),
        })
    }

    pub fn line(&self) -> String {
        format!("{LABEL}{}, {}", self.closing, self.name)
    }

    pub fn example(&self) -> String {
        format!("{},\n{}", self.closing, self.name)
    }

    pub fn from_line(line: &str) -> Option<Self> {
        let folded = line.to_lowercase();
        let lead = LEADS.iter().find(|lead| folded.starts_with(**lead))?;
        let rest = line.get(lead.len()..)?.trim().trim_matches(QUOTES);
        let (closing, name) = rest.split_once(',')?;
        Self::new(closing.trim(), name.trim().trim_matches(QUOTES))
    }

    fn from_typed(typed: &str) -> Option<Self> {
        let mut lines = typed.trim_end().rsplit('\n');
        let name = lines.next()?.trim();
        let closing = closing_line(lines.next()?)?;
        Self::new(closing, name)
    }

    fn key(&self) -> (String, String) {
        (self.closing.to_lowercase(), self.name.to_lowercase())
    }

    pub fn same_as(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

pub(super) fn sign_off_for(lines: &[String], before: &str) -> Option<SignOff> {
    let known: Vec<SignOff> = lines
        .iter()
        .filter_map(|line| SignOff::from_line(line))
        .collect();
    let (rest, current) = before.rsplit_once('\n').unwrap_or(("", before));
    let (body, closing, typed_name) = match closing_line(current) {
        Some(closing) => (rest, closing, ""),
        None => {
            let (body, prior) = rest.rsplit_once('\n').unwrap_or(("", rest));
            (body, closing_line(prior)?, current.trim_start())
        }
    };
    if body.trim().is_empty() {
        return None;
    }
    let folded = typed_name.to_lowercase();
    let extends = |sign_off: &&SignOff| sign_off.name.to_lowercase().starts_with(&folded);
    let same_closing = |sign_off: &&SignOff| sign_off.closing.eq_ignore_ascii_case(closing);
    let found = known
        .iter()
        .filter(extends)
        .find(same_closing)
        .or_else(|| known.iter().find(extends))?;
    Some(SignOff {
        closing: closing.to_string(),
        name: found.name.clone(),
    })
}

#[derive(Default)]
pub(crate) struct Notice {
    run: Option<TypedRun>,
    seen: HashMap<(String, String), u32>,
    offered: HashSet<(String, String)>,
}

impl Notice {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn accepted(&mut self) {
        if let Some(run) = &mut self.run {
            run.mark_inserted();
        }
    }

    pub(crate) fn lost(&mut self) -> Option<SignOff> {
        let run = self.run.take().filter(TypedRun::is_settled)?;
        self.count(SignOff::from_typed(&run.typed)?)
    }

    pub(crate) fn observe(&mut self, field: &FieldSnapshot, config: &Config) -> Option<SignOff> {
        if !config.uses_about() {
            self.clear();
            return None;
        }
        if field.is_password || field.composing || config.is_blocked(&field.app) {
            self.run = None;
            return None;
        }
        let Some(run) = self.run.as_mut().filter(|run| run.matches(field)) else {
            return self.restart(field);
        };
        if run.took_insert(field) {
            self.run = Some(TypedRun::begin(field));
            return None;
        }
        if run.follow(field, TYPED_TAIL_CHARS) {
            if !may_keep(field, &run.typed) {
                self.run = None;
            }
            return None;
        }
        self.restart(field)
    }

    fn restart(&mut self, field: &FieldSnapshot) -> Option<SignOff> {
        let offer = self.lost();
        self.run = Some(TypedRun::begin(field));
        offer
    }

    fn count(&mut self, sign_off: SignOff) -> Option<SignOff> {
        let key = sign_off.key();
        let seen = self.seen.entry(key.clone()).or_default();
        *seen += 1;
        (*seen >= NOTICE_AFTER && self.offered.insert(key)).then_some(sign_off)
    }
}
