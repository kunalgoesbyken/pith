mod about;
mod apps;
mod backend;
mod general;
mod home;
mod memory;
mod privacy;
mod shortcuts;
mod sources;
mod style;
mod why;

use pith_core::{Backend, Setting};

pub use about::refused_note;

use super::action::Action;
use super::layout::{Item, Row, Sheet, Voice};
use super::model::Model;
use super::page::Page;
use crate::ui::Tone;

const ROWS_PER_PAGE: usize = 6;

pub fn build(model: &Model, sheet: &mut Sheet) {
    if model.page != Page::Home {
        sheet.title(model.page.label());
    }
    match model.page {
        Page::Home => home::build(model, sheet),
        Page::General => general::build(model, sheet),
        Page::Shortcuts => shortcuts::build(model, sheet),
        Page::Apps => apps::build(model, sheet),
        Page::Model => backend::build(model, sheet),
        Page::About => about::build(model, sheet),
        Page::Memory => memory::build(model, sheet),
        Page::Privacy => privacy::build(model, sheet),
    }
}

fn backend_name(backend: &Backend) -> String {
    match backend {
        Backend::Remote { .. } => "Remote model".to_string(),
        Backend::File(_) => "Custom model".to_string(),
        Backend::Preset(preset) => format!("{} model", preset.label()),
    }
}

fn notice(model: &Model, sheet: &mut Sheet) {
    if let Some(notice) = &model.notice {
        sheet.note(notice, Voice::Alert);
    }
}

fn choice<T: Copy + PartialEq>(
    options: impl IntoIterator<Item = (String, T)>,
    current: Option<T>,
    setting: impl Fn(T) -> Setting,
) -> Vec<Item> {
    let options = options
        .into_iter()
        .map(|(label, value)| {
            let selected = current == Some(value);
            (label, selected, Action::Apply(setting(value)))
        })
        .collect();
    Item::segments(options)
}

fn pager_row(page: usize, pages: usize) -> Row {
    let turn = |label: &str, target: usize, enabled: bool| {
        Item::button(label, Tone::Standard, Action::ListPage(target)).enabled(enabled)
    };
    Row::titled(&format!("Page {} of {pages}", page + 1)).buttons(vec![
        turn("Previous", page.saturating_sub(1), page > 0),
        turn("Next", page + 1, page + 1 < pages),
    ])
}

fn switch(name: &str, on: bool, setting: impl Fn(bool) -> Setting) -> Item {
    Item::toggle(name, on, Action::Apply(setting(!on)))
}
