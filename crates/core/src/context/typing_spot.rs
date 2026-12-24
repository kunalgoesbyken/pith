use super::field::AFTER_CHARS;
use crate::FieldSnapshot;

const ENOUGH_TAIL: usize = AFTER_CHARS / 2;

impl FieldSnapshot {
    pub fn follow(&mut self, previous: &Self) {
        let same_after = self.after == previous.after;
        if same_after && self.before == previous.before {
            self.typed_here = previous.typed_here;
            self.arriving = previous.arriving;
            return;
        }
        let arriving = arriving(previous, self);
        self.arriving = arriving.unwrap_or_default();
        self.typed_here = match arriving {
            Some(ahead) => ahead == 0,
            None => same_after && !previous.before.starts_with(self.before.as_str()),
        };
    }
}

fn arriving(previous: &FieldSnapshot, field: &FieldSnapshot) -> Option<usize> {
    let (pending, tail) = previous.after.text().split_at_checked(previous.arriving)?;
    let passed = field.before.strip_prefix(previous.before.as_str())?;
    let ahead = in_front_of(tail, field.after.text())?;
    let typed = format!("{passed}{ahead}");
    (!typed.is_empty() && typed.starts_with(pending)).then_some(ahead.len())
}

fn in_front_of<'a>(tail: &str, after: &'a str) -> Option<&'a str> {
    if let Some(ahead) = after.strip_suffix(tail) {
        return Some(ahead);
    }
    if !is_long(tail) {
        return None;
    }
    after
        .char_indices()
        .map(|(at, _)| after.split_at(at))
        .take_while(|(_, rest)| is_long(rest))
        .find(|(_, rest)| tail.starts_with(rest) || rest.starts_with(tail))
        .map(|(ahead, _)| ahead)
}

fn is_long(text: &str) -> bool {
    text.chars().nth(ENOUGH_TAIL).is_some()
}
