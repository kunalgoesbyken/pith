use pith_core::{
    AppCatalog, PauseSpan, QUIT_LABEL, RESUME_LABEL, RETRY_LABEL, TrayCommand, auto_paused_label,
    menu_line,
};

use crate::host::Shown;

const OPEN_LABEL: &str = "Open settings";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Command {
        label: String,
        enabled: bool,
        command: TrayCommand,
    },
    Info(String),
    Separator,
    StartAtLogin(bool),
}

fn command(label: impl Into<String>, enabled: bool, command: TrayCommand) -> Item {
    Item::Command {
        label: label.into(),
        enabled,
        command,
    }
}

pub fn items(shown: &Shown, apps: &AppCatalog, start_at_login: Option<bool>) -> Vec<Item> {
    let view = &shown.view;
    let mut items: Vec<Item> = shown
        .auto_paused
        .iter()
        .map(|app| {
            command(
                auto_paused_label(app, apps),
                true,
                TrayCommand::ResumeApp(app.clone()),
            )
        })
        .collect();
    items.push(command(OPEN_LABEL, true, TrayCommand::Open));
    items.push(Item::Separator);
    items.push(Item::Info(menu_line(&view.status)));
    items.push(command(RETRY_LABEL, view.can_retry, TrayCommand::Retry));
    items.push(Item::Separator);
    items.extend(
        PauseSpan::CHOICES.map(|span| command(span.label(), true, TrayCommand::Pause(span))),
    );
    items.push(command(RESUME_LABEL, view.resumable(), TrayCommand::Resume));
    items.push(Item::Separator);
    items.push(command(
        menu_line(&view.app_label()),
        view.can_change_app(),
        TrayCommand::ChangeApp,
    ));
    items.push(command(
        menu_line(&view.timed_label()),
        view.can_pause_app(),
        TrayCommand::PauseApp,
    ));
    items.extend(start_at_login.map(Item::StartAtLogin));
    items.push(Item::Separator);
    items.push(command(QUIT_LABEL, true, TrayCommand::Quit));
    items
}
