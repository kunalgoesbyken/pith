use super::field::FieldKey;
use crate::FieldSnapshot;

const TYPED_STEP_CHARS: usize = 8;

pub(crate) struct TypedRun {
    key: FieldKey,
    last: String,
    pub(crate) typed: String,
    inserted: bool,
}

fn typed_at_most(field: &FieldSnapshot) -> usize {
    TYPED_STEP_CHARS.max(field.caret_moves as usize)
}

fn tail(text: &str, chars: usize) -> String {
    let skip = text.chars().count().saturating_sub(chars);
    text.chars().skip(skip).collect()
}

impl TypedRun {
    pub(crate) fn begin(field: &FieldSnapshot) -> Self {
        Self {
            key: FieldKey::of(field),
            last: field.before.clone(),
            typed: String::new(),
            inserted: false,
        }
    }

    pub(crate) fn typed_from_scratch(field: &FieldSnapshot) -> Option<Self> {
        (field.before.chars().count() <= TYPED_STEP_CHARS).then(|| Self {
            key: FieldKey::of(field),
            last: field.before.clone(),
            typed: field.before.clone(),
            inserted: false,
        })
    }

    pub(crate) fn mark_inserted(&mut self) {
        self.inserted = true;
    }

    pub(crate) fn took_insert(&mut self, field: &FieldSnapshot) -> bool {
        let took = self.inserted && self.grew(field);
        if took {
            self.inserted = false;
        }
        took
    }

    pub(crate) fn matches(&self, field: &FieldSnapshot) -> bool {
        self.key.matches(field)
    }

    pub(crate) fn grew(&self, field: &FieldSnapshot) -> bool {
        field.before.len() > self.last.len() && field.before.starts_with(self.last.as_str())
    }

    pub(crate) fn follow(&mut self, field: &FieldSnapshot, keep_chars: usize) -> bool {
        if let Some(delta) = field.before.strip_prefix(self.last.as_str()) {
            if delta.chars().count() > typed_at_most(field) {
                return false;
            }
            self.typed = tail(&format!("{}{delta}", self.typed), keep_chars);
        } else if let Some(removed) = self.last.strip_prefix(field.before.as_str()) {
            let removed = removed.chars().count();
            if removed > typed_at_most(field) || field.before.is_empty() {
                return false;
            }
            let keep = self.typed.chars().count().saturating_sub(removed);
            self.typed = self.typed.chars().take(keep).collect();
        } else {
            return false;
        }
        self.last = field.before.clone();
        true
    }
}
