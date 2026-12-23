use pith_core::{Remedy, Why};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Item, Row};
use super::super::model::Model;
use crate::ui::Tone;

fn remedy(remedy: &Remedy) -> Action {
    match remedy {
        Remedy::Command(command) => Action::Emit(UiEvent::Command(command.clone())),
        Remedy::Change(setting) => Action::Apply(setting.clone()),
    }
}

fn buttons(why: &Why) -> Vec<Item> {
    let fix = why
        .fix
        .iter()
        .map(|fix| Item::button(&fix.label, Tone::Primary, remedy(&fix.remedy)));
    let report = Item::button(
        "Report this",
        Tone::Standard,
        Action::Emit(UiEvent::ReportProblem),
    );
    fix.chain([report]).collect()
}

pub fn row(model: &Model) -> Option<Row> {
    let app = model.overview.app.as_ref()?;
    let why = model.overview.why.as_ref()?;
    Some(
        Row::titled(&format!("Why is nothing showing in {}?", app.name))
            .caption(&why.reason)
            .buttons(buttons(why)),
    )
}
