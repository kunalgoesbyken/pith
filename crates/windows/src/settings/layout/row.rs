use windows::Win32::Foundation::RECT;

use super::item::Item;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Quiet,
    Alert,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub typed: String,
    pub ghost: String,
    pub opacity: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meter {
    pub label: String,
    pub words: Vec<String>,
    pub level: u8,
}

impl Meter {
    pub fn steps(&self) -> usize {
        self.words.len().saturating_sub(1)
    }

    pub fn word(&self) -> &str {
        self.words
            .get(usize::from(self.level))
            .map_or("", String::as_str)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedMeter {
    pub label: (RECT, String),
    pub bars: Vec<(RECT, bool)>,
    pub word: (RECT, String),
}

#[derive(Clone, Debug)]
pub struct Reserve {
    pub items: Vec<Item>,
    pub caption: String,
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub title: String,
    pub caption: Option<(String, Voice)>,
    pub keys: Vec<String>,
    pub items: Vec<Item>,
    pub joined: bool,
    pub value: Option<String>,
    pub status: Option<String>,
    pub sample: Option<Sample>,
    pub reserve: Option<Reserve>,
    pub meters: Vec<Meter>,
}

impl Row {
    pub fn titled(title: &str) -> Self {
        Self {
            title: title.to_string(),
            ..Self::default()
        }
    }

    pub fn caption(self, text: &str) -> Self {
        self.voiced(text, Voice::Quiet)
    }

    pub fn voiced(self, text: &str, voice: Voice) -> Self {
        Self {
            caption: Some((text.to_string(), voice)),
            ..self
        }
    }

    pub fn keys(self, chords: Vec<String>) -> Self {
        Self {
            keys: chords,
            ..self
        }
    }

    pub fn control(self, item: Item) -> Self {
        Self {
            items: vec![item],
            ..self
        }
    }

    pub fn reserving(self, items: Vec<Item>, caption: &str) -> Self {
        Self {
            reserve: Some(Reserve {
                items,
                caption: caption.to_string(),
            }),
            ..self
        }
    }

    pub fn meters(self, meters: Vec<Meter>) -> Self {
        Self { meters, ..self }
    }

    pub fn buttons(self, items: Vec<Item>) -> Self {
        Self { items, ..self }
    }

    pub fn segments(self, items: Vec<Item>) -> Self {
        let title = self.title.clone();
        let items = items
            .into_iter()
            .map(|item| {
                let name = format!("{title}: {}", item.label);
                item.named(&name)
            })
            .collect();
        Self {
            items,
            joined: true,
            ..self
        }
    }

    pub fn value(self, text: &str) -> Self {
        Self {
            value: Some(text.to_string()),
            ..self
        }
    }

    pub fn status(self, text: &str) -> Self {
        Self {
            status: Some(text.to_string()),
            ..self
        }
    }

    pub fn sample(sample: Sample) -> Self {
        Self {
            sample: Some(sample),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyGroup {
    pub origin: (i32, i32),
    pub chord: String,
}

fn merged(area: Option<RECT>, next: RECT) -> RECT {
    area.map_or(next, |area| RECT {
        left: area.left.min(next.left),
        top: area.top.min(next.top),
        right: area.right.max(next.right),
        bottom: area.bottom.max(next.bottom),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedSample {
    pub card: RECT,
    pub area: RECT,
    pub caret: RECT,
    pub sample: Sample,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedRow {
    pub divider: RECT,
    pub title: Option<(RECT, String)>,
    pub caption: Option<(RECT, String, Voice)>,
    pub keys: Vec<KeyGroup>,
    pub separators: Vec<RECT>,
    pub value: Option<(RECT, String)>,
    pub status: Option<(RECT, String)>,
    pub sample: Option<PlacedSample>,
    pub meters: Vec<PlacedMeter>,
}

impl PlacedRow {
    fn text_areas(&self) -> impl Iterator<Item = RECT> + '_ {
        [
            self.title.as_ref().map(|(area, _)| *area),
            self.caption.as_ref().map(|(area, ..)| *area),
            self.value.as_ref().map(|(area, _)| *area),
            self.status.as_ref().map(|(area, _)| *area),
        ]
        .into_iter()
        .flatten()
    }

    pub fn text_change(&self, next: &Self) -> Option<Option<RECT>> {
        let same_frame = self.divider == next.divider
            && self.keys == next.keys
            && self.separators == next.separators
            && self.sample == next.sample
            && self.meters == next.meters;
        if !same_frame {
            return None;
        }
        let area = self
            .text_areas()
            .chain(next.text_areas())
            .fold(None, |area, next| Some(merged(area, next)));
        Some((self != next).then_some(area).flatten())
    }
}

pub fn union(area: Option<RECT>, next: RECT) -> RECT {
    merged(area, next)
}
