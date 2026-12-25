use pith_core::{KeyAction, Setting};

use super::UiEvent;
use super::page::Page;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    None,
    Go(Page),
    Apply(Setting),
    Emit(UiEvent),
    Record(KeyAction, usize),
    ChooseApp,
    ChooseHiddenApp,
    SaveHidden,
    ChooseModelsFolder,
    ChooseModelFile,
    ChooseMemoryExport,
    ChooseMemoryImport,
    ListPage(usize),
    SaveAbout,
    SaveCalendar,
    ChooseCalendarFile,
    ForgetLine(usize),
    ReviewImport,
    SkipImport(usize),
    CancelImport,
    AddImport,
}
