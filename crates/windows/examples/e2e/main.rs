use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pith_core::{Chord, Config, ModelPreset, Observer, TrayCommand, init_log};
use pith_infer::{Backend, Phase, Ready, Stage, Worker, models_dir, resolve_backend};
use pith_windows::{
    AudioInput, Faults, Gateway, Inbound, Inbox, InsertMode, Options, Reader, Source, Start, run,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

use crate::checks::ask::ask_panel;
use crate::checks::capture::{capture_exclusion, settings_capture_exclusion};
use crate::checks::diagnostics::copy_diagnostics;
use crate::checks::document::{long_document, read_cost};
use crate::checks::downloads::{
    choice_survives_a_network_failure, damaged_download_keeps_the_choice, erase_during_a_download,
    model_swap_keeps_answering, prepare_other_model, rapid_voice_toggle,
    unloadable_model_falls_back,
};
use crate::checks::expand::{
    acronyms_are_not_notes, drifting_rewrites_fall_back, expand_notes,
    tab_takes_the_phrase_over_an_abbreviation,
};
use crate::checks::fact::{cue_applies, cue_stays_quiet};
use crate::checks::idle::{elevated_app_shows_in_the_status, idle_reads_are_spaced_out};
use crate::checks::input::{
    paste_clipboard_care, paste_follows_focus, paste_read_by_a_child_process,
    session_end_hides_the_overlay, suggest_chord_reaches_the_app,
};
use crate::checks::keys::{
    accept_is_one_undo_step, accept_word_then_rest, forced_trigger, keys_without_a_suggestion,
    rapid_accept_chain, stale_keys, tab_waits_for_a_slow_read,
};
use crate::checks::language::{prompt_matches_typed_text, reader_fidelity, scripts};
use crate::checks::midline::{
    ghost_keeps_off_the_next_line, midline, midline_crowded, midline_fit, midline_typed,
    text_after_caret,
};
use crate::checks::nearby::nearby_context;
use crate::checks::onboarding::onboarding_checks;
use crate::checks::overlay::{
    overlay_anchors_without_a_usable_caret, overlay_at_screen_edge, overlay_geometry,
};
use crate::checks::pause::{auto_pause_on_ignore, pause_and_resume, toggle_hotkey};
use crate::checks::privacy::password_field;
use crate::checks::race::{
    a_pending_fix_keeps_the_typed_word, ignored_accept_is_noticed_once,
    keys_keep_their_order_around_an_accept, tab_ownership_follows_the_control,
    tab_stays_with_single_line_fields, undo_does_not_bring_the_suggestion_back,
};
use crate::checks::replyrecall::{REPLY_MESSAGE, reply_uses_recall};
use crate::checks::sources::{Scripted, connected_sources};
use crate::checks::storage::{
    config_recovery, end_of_session, erase_everything, files_that_cannot_open, hold_stores,
    memory_age, set_aside_rules, settings_notice,
};
use crate::checks::style::{learning_respects_privacy, sign_off_respects_privacy, style_learning};
use crate::checks::suggestion::{
    basic_suggestions, caret_moves, escape_then_flicker, multi_line, selection_while_visible,
    switching_fields, typing_through_and_escape,
};
use crate::checks::unload::idle_unload;
use crate::harness::fixtures::rig_config;
use crate::harness::insert::{TARGET, insert_after, insert_now, report_drops_to};
use crate::harness::memory::print_memory;
use crate::harness::rig::{Attempts, Report, Rig, Scenario};
use crate::harness::window::{
    ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_PASSWORD, spawn_form_window,
    spawn_page_window, spawn_test_window, spawn_thread_window,
};

mod checks;
#[path = "../common/mod.rs"]
mod common;
mod harness;

const PAGE_LINES: [&str; 2] = [
    "Quarterly offsite planning dinner is scheduled for Thursday 14 March at 3:30 pm in Room Fig.",
    "The marketing budget approved for the offsite dinner is 42,000 USD according to finance.",
];

use crate::checks::typo;

fn model_file(path: PathBuf) -> PathBuf {
    if !path.is_dir() {
        return path;
    }
    let config = rig_config();
    match resolve_backend(&config, ModelPreset::Granite4, &path, &|| false, &|_| {}) {
        Ok(Backend::Local { model_path, .. }) => model_path,
        Ok(_) => panic!("no local model in {}", path.display()),
        Err(error) => panic!("model in {}: {error}", path.display()),
    }
}

const REAL_KEY_SCENARIOS: [&str; 5] = ["chord", "slowtab", "racekeys", "racefix", "tabowner"];

fn selected(only: Option<&str>, name: &str) -> bool {
    only.is_none_or(|only| only.split(',').any(|part| name.contains(part.trim())))
}

fn selected_exactly(only: &str, name: &str) -> bool {
    only.split(',').any(|part| name.contains(part.trim()))
}

struct Shard {
    index: usize,
    count: usize,
}

impl Shard {
    fn from_env() -> Self {
        let Ok(value) = std::env::var("PITH_E2E_SHARD") else {
            return Self { index: 0, count: 1 };
        };
        let parsed = value.split_once('/').and_then(|(index, count)| {
            Some(Self {
                index: index.parse().ok()?,
                count: count.parse().ok()?,
            })
        });
        match parsed {
            Some(shard) if shard.index < shard.count => shard,
            _ => panic!("PITH_E2E_SHARD is index/count with index below count, got {value:?}"),
        }
    }

    fn takes(&self, position: usize) -> bool {
        position % self.count == self.index
    }
}

fn main() {
    if harness::reader::serve_if_asked() {
        return;
    }
    let mut args = std::env::args().skip(1);
    let model = model_file(PathBuf::from(
        args.next().expect("model path or model folder"),
    ));
    let out_dir = PathBuf::from(args.next().unwrap_or_else(|| ".".into()));
    let only = std::env::var("PITH_E2E_ONLY")
        .ok()
        .filter(|only| !only.trim().is_empty());
    let shard = Shard::from_env();
    let real_keys = only.as_deref().is_some_and(|o| {
        REAL_KEY_SCENARIOS
            .iter()
            .any(|name| selected_exactly(o, name))
    });
    let data_dir = std::env::temp_dir().join("pith-e2e-data");
    let _ = std::fs::remove_dir_all(&data_dir);
    init_log(&data_dir.join("pith.log"));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    println!("--- onboarding");
    let onboarding_failed = if shard.takes(0)
        && only
            .as_deref()
            .is_none_or(|o| selected_exactly(o, "onboarding"))
    {
        onboarding_checks()
    } else {
        0
    };
    let holding_stores = only
        .as_deref()
        .is_some_and(|o| selected_exactly(o, "heldfiles"));
    if holding_stores {
        hold_stores(&data_dir);
    }
    print_memory("idle, model not loaded");
    let a = spawn_test_window("Pith e2e target", 60, 60, ES_MULTILINE | ES_AUTOVSCROLL);
    let b = spawn_test_window("Pith e2e second", 60, 290, ES_MULTILINE | ES_AUTOVSCROLL);
    let secret = spawn_test_window("Pith e2e secret", 60, 520, ES_AUTOHSCROLL);
    let locked = spawn_test_window("Pith e2e locked", 60, 750, ES_PASSWORD | ES_AUTOHSCROLL);
    let form = spawn_form_window("Pith e2e form", 1000, 60);
    let thread = spawn_thread_window("Pith e2e thread", 1000, 290, REPLY_MESSAGE);
    let page = spawn_page_window("Pith e2e page", 60, 300, &PAGE_LINES);
    TARGET.store(a.edit, Ordering::SeqCst);
    let config = Config {
        toggle_key: Chord::parse("Ctrl+F9").ok(),
        ask_key: Chord::parse("Ctrl+Shift+F7").ok(),
        accept_race_ms: 0,
        ..rig_config()
    };
    let (inbox, receiver) = Inbox::channel();
    let (ready_tx, ready_rx) = channel();
    let (status_tx, statuses) = channel();
    let done_inbox = inbox.clone();
    let ready_inbox = inbox.clone();
    let completions = Arc::new(Mutex::new(Vec::new()));
    let recorded = completions.clone();
    let threads = config.resolved_threads(pith_core::available_cores());
    let context_tokens = config.context_tokens;
    let insert_lag_ms: u64 = std::env::var("PITH_E2E_INSERT_LAG_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let idle_unload_secs: u64 = std::env::var("PITH_IDLE_UNLOAD")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let attempts = Attempts::default();
    let faults = Faults::default();
    faults.poll_every_tick(true);
    let planned_faults = faults.clone();
    let attempted = attempts.clone();
    let models = models_dir(&data_dir);
    let worker = Worker::spawn(
        config.clone(),
        Box::new(move |config, superseded| {
            let preset = config.preset(ModelPreset::Standard);
            let backend = if preset == ModelPreset::Standard {
                Ok(Backend::Local {
                    model_path: model.clone(),
                    threads,
                    context_tokens,
                    runtime: config.inference_runtime,
                    idle_unload_secs,
                })
            } else {
                prepare_other_model(config, &models, superseded)
            };
            if let Ok(mut seen) = attempted.lock() {
                seen.push((preset, backend.as_ref().err().map(|f| f.message.clone())));
            }
            backend
        }),
        Box::new(move |status| {
            println!("worker status: {status:?}");
            if let Ok(ready) = &status {
                let _ = status_tx.send(format!("{} {:?}", ready.name, ready.phase));
            }
            match status {
                Ok(Ready {
                    name,
                    phase: Phase::Loading,
                    ..
                }) => ready_inbox.post(Inbound::Preparing(Stage::Loading { file: name })),
                status => ready_inbox.post(Inbound::Ready(status)),
            }
            let _ = ready_tx.send(());
        }),
        Box::new(move |generation, result| {
            if let Ok(c) = &result {
                println!(
                    "[DONE] g{generation} {:?} logprob {} {:?} eval {}",
                    c.text,
                    c.logprob_label(),
                    c.stop,
                    c.prompt_tokens_evaluated
                );
            }
            recorded.lock().unwrap().push(result.clone());
            done_inbox.post(Inbound::Done(generation, result));
        }),
    );
    let (observer, actions) = channel();
    let (probe_tx, probed) = channel();
    let probe = Reader::spawn(
        Source::Window(&TARGET),
        config.clone(),
        Box::new(move |snapshot, served| {
            let _ = probe_tx.send((snapshot, served));
        }),
    );
    let driver_inbox = inbox.clone();
    report_drops_to(inbox.clone());
    let driver_data_dir = data_dir.clone();
    let keymap = config.keymap();
    let driver = std::thread::spawn(move || {
        let _ = ready_rx.recv_timeout(Duration::from_secs(60));
        print_memory("loaded, no request yet");
        let mut rig = Rig {
            a,
            b,
            secret,
            locked,
            form,
            thread,
            page,
            actions,
            inbox: driver_inbox,
            keymap,
            completions,
            statuses,
            probe,
            probed,
            probe_id: 0,
            report: Report {
                passed: 0,
                failed: 0,
            },
            out_dir,
            data_dir: driver_data_dir,
            latencies: Vec::new(),
            attempts,
            faults: planned_faults,
        };
        let scenarios: [(&str, Scenario); 68] = [
            ("basic", basic_suggestions),
            ("accept", accept_word_then_rest),
            ("undo", accept_is_one_undo_step),
            ("through", typing_through_and_escape),
            ("after", text_after_caret),
            ("midline", midline),
            ("fit", midline_fit),
            ("crowded", midline_crowded),
            ("typedmid", midline_typed),
            ("multiline", multi_line),
            ("fidelity", reader_fidelity),
            ("scripts", scripts),
            ("prompt", prompt_matches_typed_text),
            ("readcost", read_cost),
            ("long", long_document),
            ("chain", rapid_accept_chain),
            ("force", forced_trigger),
            ("nokeys", keys_without_a_suggestion),
            ("stale", stale_keys),
            ("escape", escape_then_flicker),
            ("selection", selection_while_visible),
            ("password", password_field),
            ("nearby", nearby_context),
            ("caret", caret_moves),
            ("pause", pause_and_resume),
            ("toggle", toggle_hotkey),
            ("diagnostics", copy_diagnostics),
            ("switch", switching_fields),
            ("geometry", overlay_geometry),
            ("autopause", auto_pause_on_ignore),
            ("typo", typo::offer_and_apply),
            ("typonbsp", typo::fix_after_a_no_break_space),
            ("typolate", typo::late_spelling),
            ("typoread", typo::served_read_fails_once),
            ("typojump", typo::word_arrives_in_one_snapshot),
            ("typodismiss", typo::dismiss_and_decline),
            ("typostale", typo::stale_accept),
            ("ignored", ignored_accept_is_noticed_once),
            ("typopast", typo::typed_past),
            ("typoend", typo::fix_ending_like_the_typo),
            ("typoskip", typo::skips),
            ("style", style_learning),
            ("styleprivate", learning_respects_privacy),
            ("signoff", sign_off_respects_privacy),
            ("capture", capture_exclusion),
            ("expand", expand_notes),
            ("expandacronym", acronyms_are_not_notes),
            ("expanddrift", drifting_rewrites_fall_back),
            ("ghostnext", ghost_keeps_off_the_next_line),
            ("tababbreviation", tab_takes_the_phrase_over_an_abbreviation),
            ("replyrecall", reply_uses_recall),
            ("sources", connected_sources),
            ("lock", session_end_hides_the_overlay),
            ("ask", ask_panel),
            ("cue", cue_applies),
            ("cuequiet", cue_stays_quiet),
            ("cfgrecover", config_recovery),
            ("cfgnotice", settings_notice),
            ("storeage", memory_age),
            ("storeerase", erase_everything),
            ("storeaside", set_aside_rules),
            ("endsession", end_of_session),
            ("hidesettings", settings_capture_exclusion),
            ("idlereads", idle_reads_are_spaced_out),
            ("elevated", elevated_app_shows_in_the_status),
            ("tabshape", tab_ownership_follows_the_control),
            ("undone", undo_does_not_bring_the_suggestion_back),
            ("typofail", typo::failed_paste_keeps_the_word),
        ];
        let listed = scenarios.len();
        for (position, (name, scenario)) in scenarios.into_iter().enumerate() {
            if !selected(only.as_deref(), name) || !shard.takes(position) {
                continue;
            }
            println!("--- {name}");
            rig.resume_target();
            scenario(&mut rig);
        }
        for (name, scenario) in [
            ("pastefocus", paste_follows_focus as Scenario),
            ("pasteclip", paste_clipboard_care),
            ("pasteread", paste_read_by_a_child_process),
            ("chord", suggest_chord_reaches_the_app),
            ("slowtab", tab_waits_for_a_slow_read),
            ("racekeys", keys_keep_their_order_around_an_accept),
            ("racefix", a_pending_fix_keeps_the_typed_word),
            ("tabowner", tab_stays_with_single_line_fields),
        ] {
            if only.as_deref().is_some_and(|o| selected_exactly(o, name)) {
                println!("--- {name}");
                rig.resume_target();
                scenario(&mut rig);
            }
        }
        if shard.takes(listed) && only.as_deref().is_none_or(|o| selected_exactly(o, "edge")) {
            println!("--- edge");
            rig.resume_target();
            overlay_at_screen_edge(&mut rig);
        }
        if shard.takes(listed + 1)
            && only
                .as_deref()
                .is_none_or(|o| selected_exactly(o, "anchor"))
        {
            println!("--- anchor");
            rig.resume_target();
            overlay_anchors_without_a_usable_caret(&mut rig);
        }
        if holding_stores {
            println!("--- heldfiles");
            rig.resume_target();
            files_that_cannot_open(&mut rig);
        }
        let downloads: [(&str, Scenario); 6] = [
            ("voicetoggle", rapid_voice_toggle),
            ("netfail", choice_survives_a_network_failure),
            ("damaged", damaged_download_keeps_the_choice),
            ("loadfail", unloadable_model_falls_back),
            ("modelswap", model_swap_keeps_answering),
            ("erase", erase_during_a_download),
        ];
        for (name, scenario) in downloads {
            if only
                .as_deref()
                .is_some_and(|only| selected_exactly(only, name))
            {
                println!("--- {name}");
                rig.resume_target();
                scenario(&mut rig);
            }
        }
        print_memory("loaded, after scenarios");
        if idle_unload_secs > 0
            && only
                .as_deref()
                .is_none_or(|o| selected_exactly(o, "unload"))
        {
            println!("--- unload");
            idle_unload(&mut rig, Duration::from_secs(idle_unload_secs));
        }
        rig.latencies.sort_unstable();
        println!(
            "\nlast keystroke -> ghost text latency (ms): {:?}",
            rig.latencies
        );
        println!(
            "RESULT: {} passed, {} failed",
            rig.report.passed, rig.report.failed
        );
        rig.command(TrayCommand::Quit);
        rig.report.failed
    });
    let config_path = data_dir.join("config.toml");
    let options = Options {
        start: Start::Tray,
        source: Source::Window(&TARGET),
        insert: InsertMode::Custom(match insert_lag_ms {
            0 => Box::new(insert_now),
            lag => Box::new(move |text| insert_after(text, Duration::from_millis(lag))),
        }),
        tray: false,
        poll_ms: 50,
        config_path: Some(config_path),
        observer: Observer::new(observer),
        global_keys: real_keys,
        data_dir: Some(data_dir),
        recommended: ModelPreset::Standard,
        updater: None,
        audio: AudioInput::Microphone,
        sources: Some(Arc::new(Scripted) as Arc<dyn Gateway>),
        faults,
    };
    run(config, worker, inbox, receiver, options).expect("run");
    let failed = driver.join().unwrap_or_else(|_| {
        println!("[FAIL] the e2e driver panicked");
        1
    });
    std::process::exit(if failed + onboarding_failed == 0 {
        0
    } else {
        1
    });
}
