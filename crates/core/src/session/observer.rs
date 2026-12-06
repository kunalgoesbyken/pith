use std::sync::mpsc::Sender;

use crate::{Action, AskReport, Attribution, Correction, Drawn, Placement, TextStyle};

#[derive(Clone, Debug, Default)]
pub struct Observer(Option<Sender<Action>>);

impl Observer {
    pub fn new(sender: Sender<Action>) -> Self {
        Self(Some(sender))
    }

    pub fn observe(&self, action: &Action) {
        if matches!(
            action,
            Action::Show { .. } | Action::Offer { .. } | Action::Asked(_)
        ) {
            return;
        }
        self.send(|| action.clone());
    }

    pub fn observe_shown(
        &self,
        outcome: Drawn,
        cuts: Vec<String>,
        placement: Placement,
        style: TextStyle,
        source: Option<Attribution>,
    ) {
        let Drawn::Shown(index) = outcome else { return };
        let Some(cut) = cuts.into_iter().nth(index) else {
            return;
        };
        self.send(|| Action::Show {
            cuts: vec![cut],
            placement,
            style,
            source,
        });
    }

    pub fn observe_asked(&self, report: AskReport) {
        self.send(|| Action::Asked(report));
    }

    pub fn observe_offered(&self, outcome: Drawn, correction: Correction, placement: Placement) {
        if matches!(outcome, Drawn::Shown(_)) {
            self.send(|| Action::Offer {
                correction,
                placement,
            });
        }
    }

    fn send(&self, action: impl FnOnce() -> Action) {
        if let Some(sender) = &self.0 {
            let _ = sender.send(action());
        }
    }
}
