mod about;
mod cues;
mod edits;
mod figures;
mod memory;
mod personas;
mod recall;
mod reply;
mod report;
mod samples;
mod tone;

use std::path::{Path, PathBuf};
use std::time::Instant;

use about::Mode as About;
use cues::Mode;
use memory::Mode as MemoryMode;
use personas::Style;
use pith_core::{
    After, AppCatalog, Completer, Completion, CompletionRequest, Config, FieldParts, FieldSnapshot,
    InferenceRuntime, ModelPreset, Primer, Profile, RawCue, Recall, Recent, StyleMemory,
    Surrounding, TabAccepts, build, estimate_tokens,
};
use pith_infer::{LlamaModelHandle, LlamaSession, download};
use recall::Corpus;
use report::{
    Prompt, Record, Retrieval, Shown, Stats, Tab, dump, print_edit_header, print_edit_row,
    print_estimator, print_header, print_positions, print_recall, print_row, print_stops,
    print_sweep, show, trace,
};
use samples::Sample;

const JUNK: [&str; 2] = ["zq", " mistaken"];
const CORRECTION_EVERY: usize = 4;
const SAMPLE_FIELD: u64 = 0;
const DISTRACTION_FIELD: u64 = 1;
const DISTRACTION_SPAN: usize = 40;
const DISTRACTION_TITLE: &str = "Notes";
const LEAVE_ONE_OUT_EVERY: usize = 4;
const DISTRACTION_TEXT: &str = "Remember to book the venue for the offsite and send the agenda to the whole team before Friday. Also ask finance whether the budget for travel has been approved yet so we can";

struct Options {
    model: PathBuf,
    models: PathBuf,
    threads: usize,
    config: Config,
    tab: Option<TabAccepts>,
    only: Option<String>,
    stride: Option<usize>,
    distract_every: usize,
    nearby: Mode,
    corpus: Corpus,
    recall_samples: bool,
    tone: bool,
    people: bool,
    memory: MemoryMode,
    memory_samples: bool,
    memory_model: Option<PathBuf>,
    fill: usize,
    edits: bool,
    remembered: pith_core::Memory,
    about: About,
    about_samples: bool,
    figure_samples: bool,
    profile: Profile,
    recent: Recent,
    style: Style,
    eval: Style,
    sweep: bool,
    reply: bool,
    reply_least: Option<f64>,
    reply_variant: usize,
    probe: bool,
    verbose: bool,
    warm: bool,
    start: Option<usize>,
    titles: bool,
    dump: Option<String>,
    trace: Option<String>,
}

fn parse<T: std::str::FromStr>(key: &str, value: &str) -> T {
    value
        .parse()
        .unwrap_or_else(|_| panic!("bad value for {key}: {value}"))
}

fn parse_tab(value: &str) -> TabAccepts {
    match value {
        "phrase" => TabAccepts::Phrase,
        "all" => TabAccepts::All,
        _ => panic!("bad value for tab_accepts: {value}"),
    }
}

fn model_file(model: &Path, models: &Path) -> PathBuf {
    if model.is_file() {
        return model.to_path_buf();
    }
    let id = model.to_string_lossy().into_owned();
    let preset: ModelPreset = serde_json::from_value(serde_json::Value::String(id.clone()))
        .unwrap_or_else(|_| panic!("{id} is not a model file or a model id"));
    download(preset.spec(), models, &|| false, &|_| {}).expect("download")
}

fn print_catalog() {
    for preset in ModelPreset::ALL {
        let id = serde_json::to_value(preset).expect("model id");
        println!("{}", id.as_str().expect("model id"));
    }
}

fn options() -> Options {
    let mut args = std::env::args().skip(1);
    let mut options = Options {
        model: PathBuf::from(args.next().expect("model path or model id")),
        models: std::env::temp_dir().join("pith-bench-models"),
        threads: pith_core::MEASURED_THREADS,
        config: Config::default(),
        tab: None,
        only: None,
        stride: None,
        distract_every: 0,
        nearby: Mode::Off,
        corpus: Corpus::Off,
        recall_samples: false,
        tone: false,
        people: false,
        memory: MemoryMode::Off,
        memory_samples: false,
        memory_model: None,
        fill: 0,
        edits: false,
        remembered: pith_core::Memory::default(),
        about: About::Off,
        about_samples: false,
        figure_samples: false,
        profile: Profile::default(),
        recent: Recent::default(),
        style: Style::Off,
        eval: Style::Off,
        sweep: false,
        reply: false,
        reply_least: None,
        reply_variant: 0,
        probe: false,
        verbose: false,
        warm: false,
        start: None,
        titles: true,
        dump: None,
        trace: None,
    };
    for arg in args {
        let Some((key, value)) = arg.split_once('=') else {
            options.threads = parse("threads", &arg);
            continue;
        };
        let config = &mut options.config;
        match key {
            "threads" => options.threads = parse(key, value),
            "inference_runtime" => {
                config.inference_runtime = match value {
                    "cpu" => InferenceRuntime::Cpu,
                    "gpu" => InferenceRuntime::Gpu,
                    _ => panic!("inference_runtime must be cpu or gpu"),
                }
            }
            "min_continue" => config.min_continue_logprob = parse(key, value),
            "min_first" => config.min_first_word_logprob = parse(key, value),
            "min_word_end" => config.min_word_end_logprob = parse(key, value),
            "tab_accepts" => options.tab = Some(parse_tab(value)),
            "max_words" => config.max_words = parse(key, value),
            "max_tokens" => config.max_tokens = parse(key, value),
            "context_chars" => config.context_chars = parse(key, value),
            "context_tokens" => config.context_tokens = parse(key, value),
            "only" => options.only = Some(value.to_string()),
            "stride" => options.stride = Some(parse(key, value)),
            "distract" => options.distract_every = parse(key, value),
            "nearby" => options.nearby = parse(key, value),
            "nearby_tokens" => config.nearby_tokens = parse(key, value),
            "recent" => options.corpus = parse(key, value),
            "recall" => options.recall_samples = parse(key, value),
            "tone" => options.tone = parse(key, value),
            "people" => options.people = parse(key, value),
            "memory" => options.memory = parse(key, value),
            "earlier" => options.memory_samples = parse(key, value),
            "memory_model" => options.memory_model = Some(PathBuf::from(value)),
            "fill" => options.fill = parse(key, value),
            "edits" => options.edits = parse(key, value),
            "about" => options.about = parse(key, value),
            "facts" => options.about_samples = parse(key, value),
            "figures" => options.figure_samples = parse(key, value),
            "style" => options.style = parse(key, value),
            "eval" => options.eval = parse(key, value),
            "sweep" => options.sweep = parse(key, value),
            "reply" => options.reply = parse(key, value),
            "reply_least" => options.reply_least = Some(parse(key, value)),
            "reply_variant" => options.reply_variant = parse(key, value),
            "probe" => options.probe = parse(key, value),
            "verbose" => options.verbose = parse(key, value),
            "warm" => options.warm = parse(key, value),
            "start" => options.start = Some(parse(key, value)),
            "titles" => options.titles = parse(key, value),
            "dump" => options.dump = Some(value.to_string()),
            "trace" => options.trace = Some(value.to_string()),
            "models" => options.models = PathBuf::from(value),
            _ => panic!("unknown option {key}"),
        }
    }
    if let Some(tab) = options.tab {
        options.config.tab_accepts = tab;
    }
    options.model = model_file(&options.model, &options.models);
    options.config.nearby_context = options.nearby != Mode::Off;
    options.config.style_memory = options.style != Style::Off || options.tone;
    options.config.people_memory = options.people;
    options.config.recent_work = options.corpus != Corpus::Off;
    options.config.about_you = options.about != About::Off;
    options.config.long_memory = options.memory != MemoryMode::Off;
    options.config.memory_meaning = options.memory == MemoryMode::Meaning;
    if options.about != About::Off {
        options.profile = about::profile();
    }
    options.recent = recall::store(options.corpus, &options.config);
    options.remembered = memory::store(
        options.memory,
        options.memory_model.as_deref(),
        options.fill,
        options.memory_samples,
    );
    options
}

struct Query<'a> {
    field_id: u64,
    title: &'a str,
    before: String,
    after: &'a str,
    cues: &'a [RawCue],
}

struct Stores<'a> {
    style: &'a StyleMemory,
    recent: &'a Recent,
    remembered: &'a pith_core::Memory,
    about: (About, &'a Profile),
    recall: &'a mut Recall,
}

fn request_for(
    config: &Config,
    memory: &mut Stores,
    query: Query,
) -> (CompletionRequest, Primer, Retrieval) {
    let field = FieldSnapshot::from_parts(
        config,
        FieldParts {
            field_id: query.field_id,
            app: Some("bench".into()),
            window_title: query.title.into(),
            surrounding: Some(Surrounding {
                before: query.before,
                after: query.after.into(),
            }),
            has_selection: false,
            is_password: false,
            composing: false,
            private_window: false,
            language: None,
            placement: None,
            style: Default::default(),
            after_color: None,
            nearby: query.cues.to_vec(),
        },
    );
    let primer = Primer::select(memory.style, &field, config);
    let started = Instant::now();
    let recalled = match memory.about {
        (About::Always, profile) => profile.everything(),
        (_, profile) => memory.recall.pick(
            (memory.recent, profile, memory.remembered),
            &field,
            config,
            Instant::now(),
        ),
    };
    let retrieval = Retrieval {
        micros: started.elapsed().as_secs_f64() * 1e6,
        picked: recalled.lines().count(),
    };
    (build(&field, config, &primer, &recalled), primer, retrieval)
}

fn ask(
    session: &mut LlamaSession,
    config: &Config,
    memory: &mut Stores,
    query: Query,
) -> (Completion, f64, Prompt, Primer) {
    let (request, primer, retrieval) = request_for(config, memory, query);
    let prompt = Prompt {
        text: request.prompt.clone(),
        tokens: session.count_tokens(&request.prompt),
        estimate: estimate_tokens(&request.prompt),
        retrieval,
    };
    let started = Instant::now();
    let completion = session.complete(&request, &|| false).expect("complete");
    (
        completion,
        started.elapsed().as_secs_f64() * 1e3,
        prompt,
        primer,
    )
}

fn title_of(sample: &Sample, options: &Options) -> &'static str {
    if options.titles { sample.title } else { "" }
}

fn advance(shown: Option<&Shown>, step: usize, options: &Options) -> (usize, Tab) {
    if let Some(stride) = options.stride {
        return (stride, Tab::default());
    }
    match shown {
        Some(shown) if options.tab.is_some() && shown.tab.right > 0 => (shown.tab.right, shown.tab),
        Some(shown) if options.tab.is_none() && shown.accepted > 0 => (
            shown.resume_after(),
            Tab {
                right: shown.accepted,
                ..Tab::default()
            },
        ),
        _ => (1 + step % 3, Tab::default()),
    }
}

fn replay(
    session: &mut LlamaSession,
    options: &Options,
    (sample, style): (&Sample, &StyleMemory),
    all: &mut Vec<Record>,
    warm: bool,
) -> Stats {
    let mut recall = Recall::default();
    let mut memory = Stores {
        style,
        recent: &options.recent,
        remembered: &options.remembered,
        about: (options.about, &options.profile),
        recall: &mut recall,
    };
    let chars: Vec<char> = sample.text.chars().collect();
    let config = &options.config;
    let cues = cues::raw(&sample.name, options.nearby);
    let mut stats = Stats::default();
    let mut position = options
        .start
        .unwrap_or(sample.start)
        .min(chars.len().saturating_sub(1));
    stats.add_chars(chars.len() - position);
    let (mut step, mut after_junk, mut cold) = (0, false, !warm);
    if warm {
        let focused: String = chars[..position].iter().collect();
        let (request, _, _) = request_for(
            config,
            &mut memory,
            Query {
                field_id: SAMPLE_FIELD,
                title: title_of(sample, options),
                before: focused,
                after: sample.suffix,
                cues: &cues,
            },
        );
        session.warm(&request, &|| false);
    }
    while position < chars.len() {
        let prefix: String = chars[..position].iter().collect();
        if sample.corrections && step % CORRECTION_EVERY == 2 {
            let junk = format!("{prefix}{}", JUNK[step / CORRECTION_EVERY % JUNK.len()]);
            let (completion, ms, prompt, primer) = ask(
                session,
                config,
                &mut memory,
                Query {
                    field_id: SAMPLE_FIELD,
                    title: title_of(sample, options),
                    before: junk.clone(),
                    after: sample.suffix,
                    cues: &cues,
                },
            );
            stats.latency_only(&Record {
                sample: sample.name.clone(),
                position,
                before: junk,
                after: sample.suffix.into(),
                rest: String::new(),
                evaluated: completion.prompt_tokens_evaluated,
                completion,
                ms,
                prompt,
                primer,
            });
            after_junk = true;
        }
        if options.distract_every > 0 && step % options.distract_every == options.distract_every - 1
        {
            let typed = DISTRACTION_TEXT.len() - DISTRACTION_SPAN
                + (step / options.distract_every) % DISTRACTION_SPAN;
            let text = &DISTRACTION_TEXT[..typed];
            let (completion, ms, prompt, primer) = ask(
                session,
                config,
                &mut memory,
                Query {
                    field_id: DISTRACTION_FIELD,
                    title: DISTRACTION_TITLE,
                    before: text.to_string(),
                    after: "",
                    cues: &[],
                },
            );
            stats.latency_only(&Record {
                sample: sample.name.clone(),
                position,
                before: String::new(),
                after: After::default(),
                rest: String::new(),
                evaluated: completion.prompt_tokens_evaluated,
                completion,
                ms,
                prompt,
                primer,
            });
        }
        let (completion, ms, prompt, primer) = ask(
            session,
            config,
            &mut memory,
            Query {
                field_id: SAMPLE_FIELD,
                title: title_of(sample, options),
                before: prefix.clone(),
                after: sample.suffix,
                cues: &cues,
            },
        );
        let record = Record {
            sample: sample.name.clone(),
            position,
            before: prefix,
            after: sample.suffix.into(),
            rest: chars[position..].iter().collect(),
            evaluated: completion.prompt_tokens_evaluated,
            completion,
            ms,
            prompt,
            primer,
        };
        let shown = show(&record, config);
        let (moved, taken) = advance(shown.as_ref(), step, options);
        if cold {
            println!(
                "  {:<14} cold {:.0} ms, {} prompt tokens",
                sample.name, record.ms, record.evaluated
            );
            cold = false;
        } else {
            stats.record(&record, shown.as_ref(), taken, config);
            if after_junk {
                stats.after_backspace(&record);
            }
        }
        after_junk = false;
        if options.verbose {
            println!(
                "  {:>5.0} ms ev {:>3} tok {:>2} first {:>6.2} pos {:>4} {:?} -> {:?} (rest {:?})",
                record.ms,
                record.evaluated,
                record.completion.tokens,
                record.completion.first_word_logprob.unwrap_or(f32::NAN),
                position,
                record
                    .before
                    .chars()
                    .rev()
                    .take(24)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>(),
                shown.as_ref().map(|s| s.text.as_str()),
                record.rest.chars().take(24).collect::<String>(),
            );
        }
        all.push(record);
        position += moved;
        step += 1;
    }
    stats
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Standard,
    HeldOut,
    LeaveOneOut,
    Recall,
    Facts,
    Misses,
    Figures,
    Memory,
    MemoryControl,
    Tone,
    EditMid,
    EditEnd,
}

struct Case {
    sample: Sample,
    memory: StyleMemory,
    group: Group,
}

fn cases(options: &Options) -> Vec<Case> {
    let memory = options.style.memory();
    let mut cases: Vec<Case> = samples::all()
        .into_iter()
        .map(|sample| Case {
            sample,
            memory: memory.clone(),
            group: Group::Standard,
        })
        .collect();
    if options.recall_samples {
        cases.extend(recall::samples().into_iter().map(|sample| Case {
            sample,
            memory: memory.clone(),
            group: Group::Recall,
        }));
    }
    if options.tone {
        let memory = tone::memory();
        cases.extend(tone::samples().into_iter().map(|sample| Case {
            sample,
            memory: memory.clone(),
            group: Group::Tone,
        }));
    }
    if options.memory_samples {
        cases.extend(memory::samples().into_iter().map(|sample| Case {
            memory: memory.clone(),
            group: memory::group(&sample.name),
            sample,
        }));
    }
    if options.edits {
        for middle in [true, false] {
            cases.extend(edits::samples(middle).into_iter().map(|sample| Case {
                sample,
                memory: memory.clone(),
                group: if middle {
                    Group::EditMid
                } else {
                    Group::EditEnd
                },
            }));
        }
    }
    if options.figure_samples {
        cases.extend(figures::samples().into_iter().map(|sample| Case {
            sample,
            memory: memory.clone(),
            group: Group::Figures,
        }));
    }
    if options.about_samples {
        cases.extend(about::samples().into_iter().map(|sample| Case {
            memory: memory.clone(),
            group: about::group(&sample.name),
            sample,
        }));
    }
    let Some(persona) = options.eval.persona() else {
        return cases;
    };
    for (index, text) in persona.held_out.iter().enumerate() {
        cases.push(Case {
            sample: samples::notes(format!("held-{index}"), text),
            memory: memory.clone(),
            group: Group::HeldOut,
        });
    }
    let every = persona.memory.entries().iter().enumerate();
    for (index, entry) in every.step_by(LEAVE_ONE_OUT_EVERY) {
        let mut without = memory.clone();
        without.forget(&entry.app, entry.sentence.as_str(), &AppCatalog::EMPTY);
        cases.push(Case {
            sample: samples::notes(format!("loo-{index}"), entry.sentence.as_str()),
            memory: without,
            group: Group::LeaveOneOut,
        });
    }
    cases
}

fn probe(options: &Options) {
    for case in cases(options) {
        let sample = &case.sample;
        let chars: Vec<char> = sample.text.chars().collect();
        let cues = cues::raw(&sample.name, options.nearby);
        let mut recall = Recall::default();
        let mut memory = Stores {
            style: &case.memory,
            recent: &options.recent,
            remembered: &options.remembered,
            about: (options.about, &options.profile),
            recall: &mut recall,
        };
        let (mut picked, mut first) = (0, None);
        let mut found: std::collections::BTreeMap<&str, usize> = Default::default();
        let steps = chars.len() - sample.start;
        for position in sample.start..chars.len() {
            let query = Query {
                field_id: SAMPLE_FIELD,
                title: title_of(sample, options),
                before: chars[..position].iter().collect(),
                after: sample.suffix,
                cues: &cues,
            };
            let (request, _, retrieval) = request_for(&options.config, &mut memory, query);
            if retrieval.picked > 0 {
                picked += 1;
                first.get_or_insert(position - sample.start);
                for text in memory::found_in(&request.prompt) {
                    *found.entry(text).or_default() += 1;
                }
            }
        }
        println!(
            "probe {:<20} picked in {:>3} of {:>3} positions, first at +{:?}, items {:?}",
            sample.name,
            picked,
            steps,
            first,
            found
                .iter()
                .map(|(text, count)| (text.chars().take(28).collect::<String>(), *count))
                .collect::<Vec<_>>()
        );
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("catalog") {
        print_catalog();
        return;
    }
    let options = options();
    if options.probe {
        probe(&options);
        return;
    }
    let started = Instant::now();
    let handle =
        LlamaModelHandle::load_with_runtime(&options.model, options.config.inference_runtime)
            .expect("load");
    let mut session = handle
        .session(options.threads, options.config.context_tokens)
        .expect("session");
    println!(
        "model {} threads {} load {:.0} ms\nconfig: tab {:?} min_first {} min_word_end {} min_context {} min_continue {} max_words {} max_tokens {} context_chars {} context_tokens {} nearby {:?} nearby_tokens {} recent {:?} about {:?} memory {:?} style {:?} eval {:?} tone {} people {}\n",
        options.model.file_name().unwrap().to_string_lossy(),
        options.threads,
        started.elapsed().as_secs_f64() * 1e3,
        options.config.tab_accepts,
        options.config.min_first_word_logprob,
        options.config.min_word_end_logprob,
        options.config.min_context_chars,
        options.config.min_continue_logprob,
        options.config.max_words,
        options.config.max_tokens,
        options.config.context_chars,
        options.config.context_tokens,
        options.nearby,
        options.config.nearby_tokens,
        options.corpus,
        options.about,
        options.memory,
        options.style,
        options.eval,
        options.tone,
        options.people,
    );
    if options.reply {
        reply::run(
            &mut session,
            &options.config,
            (options.reply_least, options.reply_variant),
            options.verbose,
        );
        return;
    }
    let mut total = Stats::default();
    let mut midline = Stats::default();
    let mut held = Stats::default();
    let mut left_out = Stats::default();
    let mut recalled = Stats::default();
    let mut toned = Stats::default();
    let mut facts = Stats::default();
    let mut misses = Stats::default();
    let mut figured = Stats::default();
    let mut earlier = Stats::default();
    let mut earlier_control = Stats::default();
    let mut overall = Stats::default();
    let mut edit_mid = Stats::default();
    let mut edit_end = Stats::default();
    let mut rows = Vec::new();
    let mut records = Vec::new();
    for case in cases(&options) {
        let sample = &case.sample;
        if options
            .only
            .as_ref()
            .is_some_and(|only| !sample.name.contains(only.as_str()))
        {
            continue;
        }
        let warm = options.warm || matches!(case.group, Group::EditMid | Group::EditEnd);
        let stats = replay(
            &mut session,
            &options,
            (sample, &case.memory),
            &mut records,
            warm,
        );
        let group = match (case.group, sample.suffix.is_empty()) {
            (Group::Standard, true) => &mut total,
            (Group::Standard, false) => &mut midline,
            (Group::HeldOut, _) => &mut held,
            (Group::LeaveOneOut, _) => &mut left_out,
            (Group::Recall, _) => &mut recalled,
            (Group::Facts, _) => &mut facts,
            (Group::Misses, _) => &mut misses,
            (Group::Figures, _) => &mut figured,
            (Group::Memory, _) => &mut earlier,
            (Group::MemoryControl, _) => &mut earlier_control,
            (Group::Tone, _) => &mut toned,
            (Group::EditMid, _) => &mut edit_mid,
            (Group::EditEnd, _) => &mut edit_end,
        };
        group.merge(&stats);
        overall.merge(&stats);
        rows.push((sample.name.clone(), stats));
    }
    println!();
    if options.edits {
        print_edit_header();
        for (name, stats) in rows.iter().filter(|(name, _)| name.starts_with("edit-")) {
            print_edit_row(name, stats);
        }
        print_edit_row("EDIT-MID", &edit_mid);
        print_edit_row("EDIT-EOL", &edit_end);
        println!();
    }
    print_header();
    for (name, stats) in &rows {
        print_row(name, stats);
    }
    print_row("TOTAL", &total);
    print_row("MID-LINE", &midline);
    print_row("HELD-OUT", &held);
    print_row("LEAVE-ONE-OUT", &left_out);
    print_row("RECALL", &recalled);
    print_row("ABOUT-FACTS", &facts);
    print_row("ABOUT-MISSES", &misses);
    print_row("FIGURES", &figured);
    print_row("MEMORY", &earlier);
    print_row("MEMORY-CONTROL", &earlier_control);
    print_row("TONE", &toned);
    print_stops("ALL", &overall);
    print_positions("TOTAL", &total);
    print_positions("ALL", &overall);
    print_estimator("ALL", &overall);
    print_recall("TOTAL", &total);
    print_recall("RECALL", &recalled);
    print_recall("ABOUT-FACTS", &facts);
    print_recall("ABOUT-MISSES", &misses);
    print_recall("MEMORY", &earlier);
    print_recall("MEMORY-CONTROL", &earlier_control);
    for (name, stats) in rows.iter().filter(|(name, _)| {
        ["recall-", "about-", "memory-"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
    }) {
        print_recall(name, stats);
    }
    for (name, stats) in &rows {
        print_estimator(name, stats);
    }
    for (name, stats) in &rows {
        if !stats.misses.is_empty() {
            println!(
                "prompt re-evaluations above threshold [{name}] (position, tokens): {:?}",
                stats.misses
            );
        }
    }
    figures::print(&records, &options.config);
    if options.sweep {
        print_sweep(&records, &options.config);
    }
    if let Some(path) = &options.dump {
        dump(&records, &options.config, path);
    }
    if let Some(path) = &options.trace {
        trace(&records, path);
    }
}
