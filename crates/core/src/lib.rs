mod about;
mod apps;
mod civil;
mod config;
mod context;
mod engine;
mod facts;
mod files;
mod input;
mod log;
mod memory;
mod recent;
mod redact;
mod render;
mod session;
mod sources;
mod style;
mod text;
mod types;
mod vault;
mod waiting;

pub use about::{
    MAX_LINE_CHARS, MAX_LINES, NOTICE_AFTER, Profile, ProfileStore, SOURCE as ABOUT_SOURCE,
    SignOff, Tidied,
};
pub use apps::{Access, AppCatalog, AppIds, app_name};
pub use civil::{
    SECONDS_PER_DAY, SECONDS_PER_HOUR, SECONDS_PER_MINUTE, civil_from_days, days_from_civil,
};
pub use config::access::AppText;
pub use config::catalog::{
    ACCURACY_CUTOFFS_PCT, MEASURED_THREADS, ModelEntry, ModelSpec, SPEED_CUTOFFS_MS,
};
pub use config::preset::{Hardware, ModelPreset, available_cores};
pub use config::reach::Reach;
pub use config::recover::{Ignored, Recovered};
pub use config::setting::{
    Backend, IDLE_UNLOAD_CHOICES, Length, Setting, Suggestions, thread_choices,
};
pub use config::{
    AppsMode, CONFIG_FILE, Config, InferenceRuntime, Keymap, MAX_GHOST_OPACITY,
    MAX_PRIVATE_TITLE_CHARS, MAX_PRIVATE_TITLES, MAX_TYPO_SKIP_WORDS, MIN_GHOST_OPACITY,
    TabAccepts, TriggerMode,
};
pub use context::after_caret::has_text_after;
pub use context::budget::estimate_tokens;
pub use context::expand::MESSAGE_LEAD;
pub use context::field::{AFTER_CHARS, FieldParts, Surrounding, is_redacted, normalize};
pub use context::figures::{FIGURE_SURE_LOGPROB, figures, invented_figure};
pub use context::flaws::{Flaw, flaw};
pub use context::nearby::{CueKind, Nearby, NearbyCache, RawCue, WALK};
pub use context::policy::{SkipReason, check};
pub use context::prompt::{CompletionRequest, Gate, build, confident_text, suggestion};
pub use context::reply::{Dropped, REPLY_LEAD, build_reply, checked_reply, reply_suggestion};
pub use context::title::key as window_key;
pub use engine::{Action, AskReport, Engine, Event, LANDING_GRACE, MAX_ASK_HITS, SelectOutcome};
pub use files::{SetAside, erase_owned, expire_copies, fnv1a, set_aside_notice, take_set_aside};
pub use input::chord::{Chord, Key};
pub use input::keys::{
    Binding, KeyAction, Keys, Press, PressQueue, Registrar, SHELL_HOLD_LIMIT, WINDOWS_HOLD_CEILING,
    WINDOWS_HOLD_LIMIT, key_wait,
};
pub use log::{
    LOG_FILE, after_panic, app_notes, current_log, init_log, log, log_app, log_completion,
    log_once, log_panics, log_tail,
};
pub use memory::{
    Embed, Forgetting, Imported, Item as MemoryItem, Kind as MemoryKind, Memory, MemoryStore, Note,
    RETENTION_DAYS as MEMORY_RETENTION_DAYS, age_text, export_json, import_json, matches_query,
    read_export,
};
pub use recent::{
    Attribution, Glimpse, Hit, RAW_CHARS, RECALL_TOKENS, Recall, Recalled, Recent, Remembered,
    WINDOW, is_private_title, may_ask, may_look, may_recall,
};
pub use redact::{hide_paths, hide_remote};
pub use render::color::{CHANNEL_MAX, Rgb, argb};
pub use render::emphasis::Emphasis;
pub use render::ink::{
    blend, contrast, ink, median_by_luminance, next_word_alpha, readable_opacity,
};
pub use render::layout::{Flow, is_rtl, layout, lines_that_fit, strong_span};
pub use render::mark::{
    CREAM, CUT, CUT_16, CUT_24, Disc, Drawing, INK, Look, ORANGE, PAUSED_GREY, drawing, render_mark,
};
pub use render::placement::{Placement, place};
pub use render::scale::{BASE_DPI, Scale};
pub use render::scene::{
    Form, KEYCAP_FONT_PX, KeycapLabel, PILL_ELEVATION, PILL_FONT_PX, Placed, Point, Size, Surface,
    fit_cuts, inline_anchor, inline_font_px, keycap_label_origin,
};
pub use render::shading::{Pill, PillStyle, Scheme, Shading};
pub use session::crash::{CRASH_NOTICE, RUNNING_MARKER, begin_run, end_run};
pub use session::diagnostics::Diagnostics;
pub use session::download::duration;
pub use session::download::{Meter, Transfer, megabytes};
pub use session::observer::Observer;
pub use session::pause::{
    APP_PAUSE_MINUTES, AUTO_PAUSE_MINUTES, PAUSE_FILE, PAUSE_KEPT_NOTICE, Pause, PauseSpan, Pauses,
};
pub use session::preferences::Preferences;
pub use session::report::{ISSUES, REPOSITORY, Report};
pub use session::standing::Standing;
pub use session::stats::{Counts, Day, HISTORY_DAYS, Ledger, Stats};
pub use session::status::{
    DOWNLOADING_TITLE, MODEL_READY_NOTICE, Model, Notice, Status, model_failed_notice, skip_label,
};
pub use session::tray::{
    FORGET_ITEM_LABEL, FORGET_MENU_LABEL, ForegroundApp, ForgetChoice, KEEP_NOTHING_LABEL,
    PAUSE_MEMORY_LABEL, QUIT_LABEL, RESUME_LABEL, RESUME_MEMORY_LABEL, RETRY_LABEL, TrayCommand,
    TrayView, auto_paused_label, menu_line,
};
pub use session::updates::{CheckOrigin, CheckResult, POLL_EVERY, UpdateWatch};
pub use session::why::{Fix, Quiet, Remedy, Why};
pub use sources::{
    Appointment, CALENDAR_AHEAD_DAYS, CALENDAR_BACK_DAYS, Entry as SourceEntry, Kind as SourceKind,
    Letter, Link, MAIL_DAYS, MAX_ENTRIES, MAX_ICS_BYTES, MAX_MBOX_BYTES,
    RETENTION_DAYS as SOURCE_RETENTION_DAYS, SourceStore, Sources, Zone, appointment_entry,
    calendar_too_large, letter_entry, parse_link, read_calendar, read_mbox,
};
pub use style::{
    PEOPLE_CAPACITY, PERSON_CAPACITY, Person, Primer, Recipient, Sample, Sentence, StyleMemory,
    StyleStore,
};
pub use text::suffix::{After, Suffix};
pub use text::typo::{Correction, Label, Spelling};
pub use text::{
    LINE_BREAKS, SentenceEnd, clean_completion, exceeds_words, next_phrase, next_word, one_line,
    sentence_end, split_partial, tail_chars, whole_sentences,
};
pub use types::{
    Completer, Completion, Drawn, FieldSnapshot, Rect, StopReason, TextStyle, average_logprob,
};
pub use vault::{PlainVault, Vault, VaultError};
pub use waiting::{
    Item as WaitingItem, Promise, WaitingStore, find_promise, items as waiting_items,
};
