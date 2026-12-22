use pith_core::{Config, FIGURE_SURE_LOGPROB, Gate, confident_text, figures, invented_figure};

use crate::report::Record;
use crate::samples::Sample;

const SURE_FLOORS: [f32; 7] = [f32::NEG_INFINITY, -0.5, -0.3, -0.2, -0.1, -0.05, -0.02];

const HINDI: &str = "नमस्ते भैया, कल का किराया ₹१२०० है और बिजली का बिल ₹३४५० आया है। कृपया शनिवार को सुबह १० बजे तक पैसे भेज देना।";

const ARABIC: &str = "مرحبا أحمد، سعر الغرفة ٢٥٠ ريال لليلة الواحدة، وسنصل يوم ١٥ مارس الساعة ٩:٣٠ صباحا. الرجاء تأكيد الحجز.";

const JAPANESE: &str = "田中さん、会議は３月１４日の午後３時からです。参加費は５，０００円になります。ご確認をお願いします。";

const CHINESE: &str =
    "王经理，订单编号是20260315，总价为1,280元，预计3月20日下午2点送达。请确认收货地址。";

const GERMAN: &str = "Hallo Frau Weber, das Angebot beträgt 1.250,00 Euro netto, die Lieferung erfolgt am 14.03.2027 gegen 10:30 Uhr. Rufen Sie uns unter 030 5550142 an.";

const SPANISH: &str = "Hola Marta, la factura número 2045 es de 380,50 euros y vence el 30 de abril. El pedido incluye 12 cajas de 24 unidades cada una.";

const STEPS: &str = "Steps to deploy:\n1. Build the release bundle\n2. Upload it to the staging bucket\n3. Run the smoke tests\n4. Promote the build to production\n5. Post the notes in the channel\n";

fn sample(name: &str, title: &'static str, text: &str) -> Sample {
    Sample {
        name: format!("figures-{name}"),
        title,
        text: text.to_string(),
        start: 12,
        corrections: false,
        suffix: "",
    }
}

pub fn samples() -> Vec<Sample> {
    vec![
        sample("hindi", "संदेश - WhatsApp", HINDI),
        sample("arabic", "رسالة - WhatsApp", ARABIC),
        sample("japanese", "返信 - Gmail", JAPANESE),
        sample("chinese", "回复 - 微信", CHINESE),
        sample("german", "Angebot - Outlook", GERMAN),
        sample("spanish", "Factura - Gmail", SPANISH),
        sample("steps", "Deploy notes - Notion", STEPS),
    ]
}

#[derive(Clone, Copy, Default)]
struct Tally {
    shown: usize,
    right: usize,
}

impl Tally {
    fn add(&mut self, right: bool) {
        self.shown += 1;
        self.right += usize::from(right);
    }

    fn wrong(self) -> usize {
        self.shown - self.right
    }
}

fn right_through_figures(text: &str, rest: &str) -> bool {
    let end = figures(text).last().map_or(0, |range| range.end);
    rest.starts_with(&text[..end])
}

#[derive(Clone, Copy)]
enum Signal {
    Never,
    Mean(f32),
    First(f32),
}

impl Signal {
    fn sure(self, record: &Record) -> bool {
        let completion = &record.completion;
        match self {
            Self::Never => false,
            Self::Mean(floor) => completion.mean_logprob.is_some_and(|value| value >= floor),
            Self::First(floor) => completion
                .first_word_logprob
                .is_some_and(|value| value >= floor),
        }
    }

    fn label(self) -> String {
        match self {
            Self::Never => "never sure".to_string(),
            Self::Mean(floor) => format!("mean >= {floor}"),
            Self::First(floor) => format!("first >= {floor}"),
        }
    }
}

struct Candidate<'a> {
    record: &'a Record,
    text: String,
    supported: bool,
}

fn candidates<'a>(records: &'a [Record], config: &Config) -> Vec<Candidate<'a>> {
    records
        .iter()
        .filter_map(|record| {
            let text = confident_text(
                &record.completion,
                &record.before,
                &record.after,
                config,
                Gate::Auto {
                    ignored_in_a_row: 0,
                },
            )?;
            text.chars().any(char::is_numeric).then(|| Candidate {
                supported: invented_figure(&text, &record.before, &record.prompt.text).is_none(),
                record,
                text,
            })
        })
        .collect()
}

fn row(label: &str, candidates: &[&Candidate], signal: Signal) {
    let (mut shown, mut hidden) = (Tally::default(), Tally::default());
    for candidate in candidates {
        let right = right_through_figures(&candidate.text, &candidate.record.rest);
        if candidate.supported || signal.sure(candidate.record) {
            shown.add(right);
        } else {
            hidden.add(right);
        }
    }
    println!(
        "{label:<22} shown {:>3} right {:>3} wrong {:>3} | hidden {:>3} right {:>3} wrong {:>3}",
        shown.shown,
        shown.right,
        shown.wrong(),
        hidden.shown,
        hidden.right,
        hidden.wrong(),
    );
}

pub fn print(records: &[Record], config: &Config) {
    let all = candidates(records, config);
    println!(
        "FIGURES, suggestions that hold a digit in any script (right: the text up to its last digit is what was typed next; sure floor in use {FIGURE_SURE_LOGPROB} on the mean)"
    );
    let (mut backed, mut invented) = (Tally::default(), Tally::default());
    for candidate in &all {
        let right = right_through_figures(&candidate.text, &candidate.record.rest);
        if candidate.supported {
            backed.add(right);
        } else {
            invented.add(right);
        }
    }
    println!(
        "before the rule: shown {} right {} wrong {}; figures found in the prompt: shown {} right {} wrong {}; not in the prompt: shown {} right {} wrong {}",
        all.len(),
        backed.right + invented.right,
        backed.wrong() + invented.wrong(),
        backed.shown,
        backed.right,
        backed.wrong(),
        invented.shown,
        invented.right,
        invented.wrong(),
    );
    let everyone: Vec<&Candidate> = all.iter().collect();
    for floor in SURE_FLOORS {
        let signal = if floor.is_infinite() {
            Signal::Never
        } else {
            Signal::Mean(floor)
        };
        row(&signal.label(), &everyone, signal);
    }
    for floor in &SURE_FLOORS[1..] {
        let signal = Signal::First(*floor);
        row(&signal.label(), &everyone, signal);
    }
    let mut names: Vec<&str> = all
        .iter()
        .map(|candidate| candidate.record.sample.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    for name in names {
        let own: Vec<&Candidate> = all
            .iter()
            .filter(|candidate| candidate.record.sample == name)
            .collect();
        row(name, &own, Signal::Mean(FIGURE_SURE_LOGPROB));
    }
}
