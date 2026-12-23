use super::field::FieldKey;
use crate::FieldSnapshot;

const TYPED_STEP_CHARS: usize = 8;
const PASTE_CHARS_PER_MOVE: usize = 4;
const SETTLE_READS: u32 = 20;
const EARLIER_READS: usize = 2;
const CHARS_PER_MISSING_MOVE: usize = 8;

#[derive(Clone, Copy, Default)]
struct Step {
    chars: usize,
    moves: usize,
}

pub(crate) struct TypedRun {
    key: FieldKey,
    last: String,
    pub(crate) typed: String,
    inserted: bool,
    unmatched: usize,
    earlier: [Step; EARLIER_READS],
    unsettled_reads: u32,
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
            unmatched: 0,
            earlier: [Step::default(); EARLIER_READS],
            unsettled_reads: 0,
        }
    }

    pub(crate) fn typed_from_scratch(field: &FieldSnapshot) -> Option<Self> {
        (field.before.chars().count() <= TYPED_STEP_CHARS).then(|| Self {
            key: FieldKey::of(field),
            last: field.before.clone(),
            typed: field.before.clone(),
            inserted: false,
            unmatched: 0,
            earlier: [Step::default(); EARLIER_READS],
            unsettled_reads: 0,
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

    pub(crate) fn is_settled(&self) -> bool {
        self.unmatched == 0
    }

    fn spare_moves(&self) -> usize {
        let moves: usize = self.earlier.iter().map(|step| step.moves).sum();
        let chars: usize = self.earlier.iter().map(|step| step.chars).sum();
        moves.saturating_sub(chars)
    }

    fn moved_with(&mut self, chars: usize, field: &FieldSnapshot) -> bool {
        let moves = field.caret_moves as usize;
        let spare = self.spare_moves();
        self.earlier.rotate_left(1);
        self.earlier[EARLIER_READS - 1] = Step { chars, moves };
        if chars > TYPED_STEP_CHARS && moves * PASTE_CHARS_PER_MOVE + spare < chars {
            return false;
        }
        if chars <= TYPED_STEP_CHARS && self.is_settled() {
            return true;
        }
        self.unmatched = (self.unmatched + chars).saturating_sub(moves + spare);
        if self.unmatched <= TYPED_STEP_CHARS.max(chars / CHARS_PER_MISSING_MOVE) {
            self.unmatched = 0;
        }
        self.unsettled_reads = if self.is_settled() {
            0
        } else {
            self.unsettled_reads + 1
        };
        self.unsettled_reads <= SETTLE_READS
    }

    pub(crate) fn follow(&mut self, field: &FieldSnapshot, keep_chars: usize) -> bool {
        if let Some(delta) = field.before.strip_prefix(self.last.as_str()) {
            if !self.moved_with(delta.chars().count(), field) {
                return false;
            }
            self.typed = tail(&format!("{}{delta}", self.typed), keep_chars);
        } else if let Some(removed) = self.last.strip_prefix(field.before.as_str()) {
            let removed = removed.chars().count();
            if field.before.is_empty() || !self.moved_with(removed, field) {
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
