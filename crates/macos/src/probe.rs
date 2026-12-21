use std::fmt::Write;

use pith_shell::{Accessibility, Focused, Geometry};

use crate::ax::Ax;
use crate::{consent, events};

pub fn probe() -> String {
    let mut report = String::new();
    let _ = writeln!(report, "accessibility trusted: {}", consent::trusted());
    let _ = writeln!(
        report,
        "key tap can be created: {}",
        events::tap_can_be_created()
    );
    match Ax::new(Geometry::default()).focused() {
        Some(field) => {
            let _ = writeln!(report, "focused field: app {:?}", field.app());
            let _ = writeln!(report, "focused field: role {:?}", field.role());
            let _ = writeln!(report, "focused field: caret {:?}", field.position());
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
