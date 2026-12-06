use crate::{Chord, Config, KeyAction};

impl KeyAction {
    pub const ALL: [Self; 8] = [
        Self::Accept,
        Self::AcceptWord,
        Self::Trigger,
        Self::Toggle,
        Self::TabThrough,
        Self::Dictate,
        Self::Ask,
        Self::Dismiss,
    ];
    pub const REBINDABLE: [Self; 7] = [
        Self::Accept,
        Self::AcceptWord,
        Self::Trigger,
        Self::Toggle,
        Self::TabThrough,
        Self::Dictate,
        Self::Ask,
    ];

    pub const fn slots(self) -> usize {
        match self {
            Self::Accept | Self::AcceptWord => 2,
            Self::Trigger
            | Self::Dismiss
            | Self::Toggle
            | Self::TabThrough
            | Self::Dictate
            | Self::Ask => 1,
        }
    }
}

pub(crate) fn ensure_bindable(action: KeyAction, chord: Option<Chord>) -> Result<(), String> {
    if action == KeyAction::Dismiss {
        return Err("Esc always hides the suggestion.".into());
    }
    let Some(chord) = chord else {
        return Ok(());
    };
    if chord.win {
        return Err("Windows keys are reserved by Windows. Pick another key.".into());
    }
    chord.ensure_safe(&chord.to_string())?;
    match action {
        KeyAction::Toggle | KeyAction::Dictate | KeyAction::Ask => chord.ensure_global(),
        KeyAction::TabThrough => chord.ensure_tab_through(),
        _ => Ok(()),
    }
}

fn replace_at(chords: &mut Vec<Chord>, slot: usize, chord: Option<Chord>) {
    match chord {
        Some(chord) if slot < chords.len() => chords[slot] = chord,
        Some(chord) => chords.push(chord),
        None if slot < chords.len() => {
            chords.remove(slot);
        }
        None => {}
    }
}

impl Config {
    pub fn chord(&self, action: KeyAction, slot: usize) -> Option<Chord> {
        match action {
            KeyAction::Accept => self.accept_keys.get(slot).copied(),
            KeyAction::AcceptWord => self.accept_word_keys.get(slot).copied(),
            KeyAction::Dismiss => (slot == 0).then_some(Chord::ESCAPE),
            KeyAction::Trigger => self
                .force_trigger
                .then_some(self.force_trigger_key)
                .filter(|_| slot == 0),
            KeyAction::Toggle => self.toggle_key.filter(|_| slot == 0),
            KeyAction::TabThrough => self.tab_through_key.filter(|_| slot == 0),
            KeyAction::Dictate => self.dictate_key.filter(|_| slot == 0),
            KeyAction::Ask => self.ask_key.filter(|_| slot == 0),
        }
    }

    pub(crate) fn set_chord(&mut self, action: KeyAction, slot: usize, chord: Option<Chord>) {
        match (action, chord) {
            (KeyAction::Accept, chord) => replace_at(&mut self.accept_keys, slot, chord),
            (KeyAction::AcceptWord, chord) => replace_at(&mut self.accept_word_keys, slot, chord),
            (KeyAction::Trigger, Some(chord)) => {
                self.force_trigger_key = chord;
                self.force_trigger = true;
            }
            (KeyAction::Trigger, None) => self.force_trigger = false,
            (KeyAction::Toggle, chord) => self.toggle_key = chord,
            (KeyAction::TabThrough, chord) => self.tab_through_key = chord,
            (KeyAction::Dictate, chord) => self.dictate_key = chord,
            (KeyAction::Ask, chord) => self.ask_key = chord,
            (KeyAction::Dismiss, _) => {}
        }
    }

    pub fn default_keys(&self) -> Self {
        let defaults = Self::default();
        Self {
            accept_keys: defaults.accept_keys,
            accept_word_keys: defaults.accept_word_keys,
            force_trigger: defaults.force_trigger,
            force_trigger_key: defaults.force_trigger_key,
            toggle_key: defaults.toggle_key,
            tab_through_key: defaults.tab_through_key,
            dictate_key: defaults.dictate_key,
            ask_key: defaults.ask_key,
            ..self.clone()
        }
    }
}
