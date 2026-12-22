use std::sync::Arc;

use super::replacing::SelectOutcome;
use crate::{
    Attribution, Completion, CompletionRequest, Config, Correction, Drawn, FieldSnapshot,
    Forgetting, Glimpse, Hit, Memory, Note, Placement, Profile, Sample, SignOff, Spelling,
    StyleMemory, TextStyle,
};

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Event {
    Field(Option<FieldSnapshot>),
    DebounceElapsed(u64),
    Completed {
        generation: u64,
        result: Result<Completion, String>,
    },
    Accept,
    AcceptWord,
    InsertFailed,
    Dismiss,
    Drawn(Drawn),
    Spelled {
        generation: u64,
        spelling: Spelling,
    },
    Selected {
        id: u64,
        outcome: SelectOutcome,
    },
    ReplaceTimedOut(u64),
    Trigger,
    Resume(String),
    Style(Arc<StyleMemory>),
    About(Arc<Profile>),
    Memory(Arc<Memory>),
    Seen(Glimpse),
    Forget(Forgetting),
    Wipe,
    SetConfig(Box<Config>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AskReport {
    pub refused: bool,
    pub read_chars: usize,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    ScheduleDebounce {
        generation: u64,
        delay_ms: u64,
    },
    StartCompletion {
        generation: u64,
        request: CompletionRequest,
    },
    CancelCompletion,
    Warm(CompletionRequest),
    CheckSpelling {
        generation: u64,
        language: String,
        word: String,
    },
    Offer {
        correction: Correction,
        placement: Placement,
    },
    Replace {
        id: u64,
        field_id: u64,
        correction: Correction,
    },
    ArmReplaceTimeout {
        id: u64,
        delay_ms: u64,
    },
    Overwrite(String),
    Collapse {
        field_id: u64,
        text: String,
    },
    Show {
        cuts: Vec<String>,
        placement: Placement,
        style: TextStyle,
        source: Option<Attribution>,
    },
    Hide,
    Insert(String),
    ArmKeys,
    DisarmKeys,
    AutoPaused(Vec<String>),
    Tell(String),
    AcceptIgnored(String),
    SkipWord(String),
    Learn(Sample),
    Noticed(SignOff),
    Remember(Vec<Note>),
    Asked(AskReport),
}
