use std::path::PathBuf;
use std::sync::Arc;

use pith_core::{Access, Counts, ForegroundApp, MemoryKind, Model, ModelPreset, Setting};
use pith_windows::{
    AboutView, DictationView, MeaningView, MemoryLine, MemoryView, ModelsView, Overview,
    SourcesView, StatsView,
};

fn memory_line(kind: MemoryKind, text: &str, (app, title): (&str, &str), when: &str) -> MemoryLine {
    MemoryLine {
        kind,
        text: text.to_string(),
        app: app.to_string(),
        title: title.to_string(),
        when: when.to_string(),
    }
}

pub fn sample_memory() -> MemoryView {
    let lines = vec![
        memory_line(
            MemoryKind::Wrote,
            "The offsite kickoff is on Thursday 14 March at 3 pm in Room B.",
            ("Outlook", "Re: Q3 offsite"),
            "12 minutes ago",
        ),
        memory_line(
            MemoryKind::Saw,
            "Harbor Catering can serve thirty people for a total of $4,200 including drinks.",
            ("Chrome", "Quote: catering"),
            "2 hours ago",
        ),
        memory_line(
            MemoryKind::Wrote,
            "I will send the revised budget to Priya on Friday.",
            ("Slack", "design-team"),
            "yesterday",
        ),
        memory_line(
            MemoryKind::Saw,
            "Flight LH 402 from Berlin to Lisbon departs Monday 3 June at 8:45 am.",
            ("Chrome", "Flights"),
            "3 days ago",
        ),
        memory_line(
            MemoryKind::Wrote,
            "Happy to join the call, anything after five in the evening works for me.",
            ("Outlook", "Re: Call"),
            "5 days ago",
        ),
        memory_line(
            MemoryKind::Wrote,
            "Quick update for the team, the hero visuals are approved.",
            ("Slack", "design-team"),
            "9 days ago",
        ),
        memory_line(
            MemoryKind::Saw,
            "Backend engineer interview is scheduled for Wednesday 6 March at 11 am.",
            ("Notion", "Hiring plan"),
            "12 days ago",
        ),
    ];
    MemoryView {
        lines: Arc::new(lines),
        meaning: MeaningView::Ready,
    }
}

pub fn sample_overview() -> Overview {
    Overview {
        memory: sample_memory(),
        waiting: Vec::new(),
        auto_paused: Vec::new(),
        style: Vec::new(),
        about: AboutView {
            lines: [
                "My name is Kunal Roy Choudhury",
                "I work at Harbor Studio as a product designer",
                "My manager is Priya Nair",
                "I live in Bengaluru",
                "Sign-off: Thanks, Kunal",
            ]
            .map(String::from)
            .to_vec(),
            noticed: vec!["Sign-off: Best, Kunal".to_string()],
        },
        people: Vec::new(),
        sources: SourcesView::default(),
        models: ModelsView {
            downloaded: vec![
                ModelPreset::Granite4,
                ModelPreset::Standard,
                ModelPreset::Qwen35Large,
            ],
            partial: vec![ModelPreset::Large],
            stage: Model::Ready,
            local_runtime: Some(pith_core::InferenceRuntime::Cpu),
            folder: PathBuf::from(r"C:\Users\you\AppData\Local\Pith\data\models"),
        },
        dictation: DictationView::Ready,
        status: "Ready".into(),
        config_problem: None,
        stats: StatsView {
            today: Counts {
                shown: 48,
                accepted: 17,
                accepted_words: 9,
                used: 26,
                words: 112,
                chars: 640,
            },
            total: Counts {
                shown: 12_480,
                accepted: 3_912,
                accepted_words: 2_207,
                used: 5_604,
                words: 41_530,
                chars: 236_400,
            },
            days: [0, 0, 40, 220, 310, 0, 90, 180, 260, 140, 75, 330, 205, 112],
        },
        pause: None,
        app: Some(ForegroundApp {
            name: "Slack".into(),
            access: Access::On,
            switch: Some(Setting::Block("Slack".into())),
            paused_until: None,
        }),
        why: None,
        start_with_windows: true,
    }
}
