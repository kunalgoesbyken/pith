use std::time::Instant;

use super::Engine;
use crate::recent::search;
use crate::{FieldSnapshot, Glimpse, Hit, Recent};

pub const MAX_ASK_HITS: usize = 3;
const MAX_QUESTION_CHARS: usize = 1000;
const QUESTION_ENDINGS: [char; 3] = ['?', '!', '.'];

fn as_typed(question: &str) -> String {
    let clipped: String = question.chars().take(MAX_QUESTION_CHARS).collect();
    format!("{} ", clipped.trim().trim_end_matches(QUESTION_ENDINGS))
}

impl Engine {
    pub fn ask(&self, question: &str, screen: Option<Glimpse>) -> Vec<Hit> {
        if !self.config.uses_ask() {
            return Vec::new();
        }
        let app = screen
            .as_ref()
            .map(|glimpse| glimpse.app.clone())
            .unwrap_or_default();
        if self.config.is_blocked(&app) {
            return Vec::new();
        }
        let mut fresh = Recent::default();
        if let Some(glimpse) = screen {
            fresh.see_for_ask(glimpse, &self.config);
        }
        let field = FieldSnapshot {
            app,
            before: as_typed(question),
            ..Default::default()
        };
        search(
            (&self.recent, &self.about, &self.memory),
            &fresh,
            (&field, &self.config, Instant::now()),
            MAX_ASK_HITS,
        )
    }
}
