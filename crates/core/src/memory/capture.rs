use unicode_segmentation::UnicodeSegmentation;

use super::{Kind, NOTES_PER_LOOK, Note};
use crate::context::title;
use crate::context::typed::TypedRun;
use crate::recent::{Glimpse, MAX_TITLE_CHARS, is_guarded, looks_secret, may_keep, snippets};
use crate::style::{Sentence, is_personal};
use crate::text::{is_finished, open_sentence};
use crate::{Config, FieldSnapshot, app_name};

const KEEP_CHARS: usize = 320;

#[derive(Default)]
pub(crate) struct Writer {
    run: Option<TypedRun>,
    aligned: bool,
}

fn may_write(field: &FieldSnapshot, config: &Config) -> bool {
    config.uses_memory()
        && config.remembers(&field.app)
        && !field.is_password
        && !field.composing
        && !field.private_window
        && !config.is_blocked(&field.app)
}

fn keepable(text: &str) -> bool {
    !is_personal(text) && !looks_secret(text)
}

fn note(text: &str, field: &FieldSnapshot) -> Option<Note> {
    let sentence =
        Sentence::learnable(text.trim()).filter(|sentence| may_keep(field, sentence.as_str()))?;
    Some(Note {
        kind: Kind::Wrote,
        text: sentence.as_str().to_string(),
        app: app_name(&field.app).to_string(),
        title: field.window_key.clone(),
    })
}

impl Writer {
    pub(crate) fn clear(&mut self) {
        self.run = None;
    }

    pub(crate) fn accepted(&mut self) {
        if let Some(run) = &mut self.run {
            run.mark_inserted();
        }
    }

    pub(crate) fn observe(&mut self, field: &FieldSnapshot, config: &Config) -> Vec<Note> {
        if !may_write(field, config) {
            self.run = None;
            return Vec::new();
        }
        let Some(run) = self.run.as_mut().filter(|run| run.matches(field)) else {
            self.begin(field);
            return Vec::new();
        };
        if field.before.is_empty() {
            let sent = self.aligned.then(|| note(&run.typed, field)).flatten();
            self.begin(field);
            return sent.into_iter().collect();
        }
        if run.took_insert(field) {
            self.begin(field);
            return Vec::new();
        }
        if !run.follow(field, KEEP_CHARS) {
            match TypedRun::typed_from_scratch(field) {
                Some(fresh) => {
                    self.run = Some(fresh);
                    self.aligned = true;
                }
                None => self.begin(field),
            }
            return Vec::new();
        }
        self.finished(field)
    }

    fn begin(&mut self, field: &FieldSnapshot) {
        self.run = Some(TypedRun::begin(field));
        self.aligned = open_sentence(&field.before).is_empty();
    }

    fn finished(&mut self, field: &FieldSnapshot) -> Vec<Note> {
        let Some(run) = self.run.as_mut() else {
            return Vec::new();
        };
        let pieces: Vec<&str> = run.typed.unicode_sentences().collect();
        let whole = if is_finished(&run.typed) {
            pieces.len()
        } else {
            pieces.len().saturating_sub(1)
        };
        let notes = pieces[..whole]
            .iter()
            .enumerate()
            .filter(|(index, _)| *index > 0 || self.aligned)
            .filter_map(|(_, piece)| note(piece, field))
            .collect();
        let rest = pieces[whole..].concat();
        if whole > 0 {
            self.aligned = true;
        } else if run.typed.chars().count() >= KEEP_CHARS {
            self.aligned = false;
        }
        run.typed = rest;
        notes
    }
}

pub(crate) fn seen(glimpse: &Glimpse, config: &Config) -> Vec<Note> {
    if !config.uses_memory()
        || !config.remembers(&glimpse.app)
        || is_guarded(config, &glimpse.app, &glimpse.title)
    {
        return Vec::new();
    }
    let raw: String = glimpse.title.chars().take(MAX_TITLE_CHARS).collect();
    let title = title::clean(&raw, "");
    snippets(&glimpse.text)
        .into_iter()
        .filter(|snippet| keepable(snippet))
        .take(NOTES_PER_LOOK)
        .map(|text| Note {
            kind: Kind::Saw,
            text,
            app: app_name(&glimpse.app).to_string(),
            title: title.clone(),
        })
        .collect()
}
