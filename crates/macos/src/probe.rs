use std::fmt::Write;

use pith_core::Key;
use pith_shell::macos::MacLayout;
use pith_shell::{Accessibility, Focused, Geometry, Layout};

use crate::ax::Ax;
use crate::input_source;
use crate::keyboard::typed_key;
use crate::{consent, events};

const SAMPLE_LETTERS: [char; 8] = ['a', 'j', 'm', 'q', 's', 'v', 'w', 'z'];

fn shown(code: Option<u32>) -> String {
    code.map_or_else(|| "none".to_string(), |code| code.to_string())
}

pub fn probe() -> String {
    let mut report = String::new();
    let _ = writeln!(report, "accessibility trusted: {}", consent::trusted());
    let _ = writeln!(
        report,
        "key tap can be created: {}",
        events::tap_can_be_created()
    );
    let _ = writeln!(
        report,
        "input monitoring allowed: {}",
        consent::listen_allowed()
    );
    let _ = writeln!(
        report,
        "input source builds words: {}",
        input_source::composes()
    );
    for letter in SAMPLE_LETTERS {
        let _ = writeln!(
            report,
            "keycode of {letter}: {} (US table {})",
            shown(typed_key(letter)),
            shown(MacLayout.keycode(Key::Char(letter)))
        );
    }
    match Ax::new(Geometry::default()).focused() {
        Some(field) => {
            let _ = writeln!(report, "focused field: app {:?}", field.app());
            let _ = writeln!(report, "focused field: role {:?}", field.role());
            let _ = writeln!(report, "focused field: caret {:?}", field.position());
            let _ = writeln!(report, "focused field: composing {}", field.composing());
            let _ = writeln!(report, "focused field: box {:?}", field.element());
            let _ = writeln!(
                report,
                "focused field: characters before the caret {:?}",
                field.position().map(|(caret, _)| caret)
            );
        }
        None => {
            let _ = writeln!(report, "focused field: none");
        }
    }
    report
}
