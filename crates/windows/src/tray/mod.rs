pub(crate) mod update;

use std::cell::{Cell, RefCell};

use pith_core::{
    FORGET_ITEM_LABEL, FORGET_MENU_LABEL, KEEP_NOTHING_LABEL, PAUSE_MEMORY_LABEL, PauseSpan,
    QUIT_LABEL, RESUME_LABEL, RETRY_LABEL, Reach, TrayCommand, TrayView, auto_paused_label,
    log_once, menu_line, render_mark,
};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    NIF_INFO, NIIF_INFO, NIM_MODIFY, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
    Shell_NotifyIconGetRect, Shell_NotifyIconW,
};

use crate::apps::APPS;
use crate::host::appearance::Appearance;
use crate::tray::update::Update;
use crate::ui::{Taskbar, brand};

pub const POWER_TOOLTIP: &str = "Pith \u{b7} paused while battery saver is on";

fn menu_text(text: &str) -> String {
    menu_line(text).replace('&', "&&")
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct TrayFace {
    pub view: TrayView,
    pub taskbar: Taskbar,
    pub icon_px: u32,
    pub update: Update,
    pub hide_detail: bool,
}

pub enum TrayEvent {
    Command(TrayCommand),
    Update,
}

fn fill(target: &mut [u16], text: &str) {
    let room = target.len() - 1;
    let mut used = 0;
    for character in text.chars() {
        let units = character.len_utf16();
        if used + units > room {
            break;
        }
        character.encode_utf16(&mut target[used..]);
        used += units;
    }
}

fn icon_id(hwnd: HWND) -> Option<u32> {
    (1..=256).find(|&id| {
        let identifier = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: id,
            ..Default::default()
        };
        unsafe { Shell_NotifyIconGetRect(&identifier).is_ok() }
    })
}

pub struct Tray {
    menu: Menu,
    resumes: RefCell<Vec<(MenuItem, String)>>,
    icon: TrayIcon,
    status: MenuItem,
    waiting: MenuItem,
    waiting_shown: Cell<bool>,
    retry: MenuItem,
    pauses: Vec<(MenuItem, PauseSpan)>,
    resume: MenuItem,
    memory: Submenu,
    memory_pauses: Vec<(MenuItem, PauseSpan)>,
    memory_resume: MenuItem,
    forget: Submenu,
    forgotten: MenuItem,
    forget_item: MenuItem,
    forget_app: MenuItem,
    keep_nothing: MenuItem,
    app: MenuItem,
    app_timed: MenuItem,
    update: MenuItem,
    open: MenuItem,
    quit: MenuItem,
    resting_tooltip: String,
    shown: RefCell<Option<TrayFace>>,
    shell_id: Cell<Option<u32>>,
}

fn tooltip_for<'a>(view: &'a TrayView, resting: &'a str) -> &'a str {
    if view.power_paused() {
        POWER_TOOLTIP
    } else {
        view.tooltip.as_deref().unwrap_or(resting)
    }
}

fn glyph(active: bool, taskbar: Taskbar, size: u32) -> Option<Icon> {
    let look = brand::tray(taskbar, active);
    Icon::from_rgba(render_mark(size, &look), size, size).ok()
}

impl Tray {
    pub fn create(active: bool, reach: &Reach, appearance: &Appearance) -> Option<Self> {
        let menu = Menu::new();
        let status = MenuItem::new("Starting", false, None);
        let waiting = MenuItem::new("", true, None);
        let retry = MenuItem::new(RETRY_LABEL, false, None);
        let pauses: Vec<(MenuItem, PauseSpan)> = PauseSpan::CHOICES
            .into_iter()
            .map(|span| (MenuItem::new(span.label(), true, None), span))
            .collect();
        let resume = MenuItem::new(RESUME_LABEL, false, None);
        let memory = Submenu::new(PAUSE_MEMORY_LABEL, false);
        let memory_pauses: Vec<(MenuItem, PauseSpan)> = PauseSpan::MEMORY_CHOICES
            .into_iter()
            .map(|span| (MenuItem::new(span.memory_label(), true, None), span))
            .collect();
        for (item, _) in &memory_pauses {
            memory.append(item).ok()?;
        }
        let memory_resume = MenuItem::new(TrayView::default().memory_resume_label(), false, None);
        let forget = Submenu::new(FORGET_MENU_LABEL, false);
        let forgotten = MenuItem::new("", false, None);
        let forget_item = MenuItem::new(FORGET_ITEM_LABEL, true, None);
        let forget_app = MenuItem::new("", true, None);
        let keep_nothing = MenuItem::new(KEEP_NOTHING_LABEL, false, None);
        let app = MenuItem::new(TrayView::default().app_label(), false, None);
        let app_timed = MenuItem::new(TrayView::default().timed_label(), false, None);
        let update = MenuItem::new(Update::default().label(), true, None);
        let open = MenuItem::new("Open Pith", true, None);
        let quit = MenuItem::new(QUIT_LABEL, true, None);
        menu.append(&open).ok()?;
        menu.append(&PredefinedMenuItem::separator()).ok()?;
        menu.append(&status).ok()?;
        menu.append(&retry).ok()?;
        menu.append(&PredefinedMenuItem::separator()).ok()?;
        for (item, _) in &pauses {
            menu.append(item).ok()?;
        }
        menu.append(&resume).ok()?;
        menu.append(&memory).ok()?;
        menu.append(&memory_resume).ok()?;
        forget.append(&forgotten).ok()?;
        forget.append(&PredefinedMenuItem::separator()).ok()?;
        forget.append(&forget_item).ok()?;
        forget.append(&forget_app).ok()?;
        menu.append(&forget).ok()?;
        menu.append(&keep_nothing).ok()?;
        menu.append(&PredefinedMenuItem::separator()).ok()?;
        menu.append(&app).ok()?;
        menu.append(&app_timed).ok()?;
        menu.append(&update).ok()?;
        menu.append(&PredefinedMenuItem::separator()).ok()?;
        menu.append(&quit).ok()?;
        let resting_tooltip = reach.tooltip();
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .with_tooltip(&resting_tooltip)
            .with_icon(glyph(active, appearance.taskbar, appearance.icon_px)?)
            .build()
            .ok()?;
        Some(Self {
            menu,
            resumes: RefCell::new(Vec::new()),
            icon,
            status,
            waiting,
            waiting_shown: Cell::new(false),
            retry,
            pauses,
            resume,
            memory,
            memory_pauses,
            memory_resume,
            forget,
            forgotten,
            forget_item,
            forget_app,
            keep_nothing,
            app,
            app_timed,
            update,
            open,
            quit,
            resting_tooltip,
            shown: RefCell::new(None),
            shell_id: Cell::new(None),
        })
    }

    pub fn set_auto_paused(&self, apps: &[String]) {
        let mut resumes = self.resumes.borrow_mut();
        for (item, _) in resumes.drain(..) {
            let _ = self.menu.remove(&item);
        }
        for (position, app) in apps.iter().enumerate() {
            let label = auto_paused_label(app, &APPS).replace('&', "&&");
            let item = MenuItem::new(label, true, None);
            if self.menu.insert(&item, 1 + position).is_ok() {
                resumes.push((item, app.clone()));
            }
        }
    }

    fn show_waiting(&self, label: Option<String>) {
        match label {
            Some(text) => {
                self.waiting.set_text(menu_text(&text));
                if !self.waiting_shown.replace(true) {
                    let after = self
                        .menu
                        .items()
                        .iter()
                        .position(|item| item.id() == self.status.id())
                        .map_or(0, |at| at + 1);
                    let _ = self.menu.insert(&self.waiting, after);
                }
            }
            None => {
                if self.waiting_shown.replace(false) {
                    let _ = self.menu.remove(&self.waiting);
                }
            }
        }
    }

    pub fn show(&self, face: TrayFace) {
        let mut shown = self.shown.borrow_mut();
        let before = shown.as_ref();
        if before == Some(&face) {
            return;
        }
        let view = &face.view;
        if before.is_none_or(|old| old.view.status != view.status) {
            self.status.set_text(menu_text(&view.status));
        }
        if before.is_none_or(|old| old.view.waiting != view.waiting) {
            self.show_waiting(view.waiting_label());
        }
        let icon_changed = before.is_none_or(|old| {
            (old.view.active, old.taskbar, old.icon_px) != (view.active, face.taskbar, face.icon_px)
        });
        if icon_changed && let Some(icon) = glyph(view.active, face.taskbar, face.icon_px) {
            let _ = self.icon.set_icon(Some(icon));
        }
        let tooltip = tooltip_for(view, &self.resting_tooltip);
        if before.is_none_or(|old| tooltip_for(&old.view, &self.resting_tooltip) != tooltip) {
            let _ = self.icon.set_tooltip(Some(tooltip));
        }
        if before.is_none_or(|old| old.view.can_retry != view.can_retry) {
            self.retry.set_enabled(view.can_retry);
        }
        if before.is_none_or(|old| old.view.resumable() != view.resumable()) {
            self.resume.set_enabled(view.resumable());
        }
        if before.is_none_or(|old| old.view.memory != view.memory) {
            self.memory.set_enabled(view.memory);
        }
        if before.is_none_or(|old| old.view.memory_pause != view.memory_pause) {
            self.memory_resume.set_text(view.memory_resume_label());
        }
        if before.is_none_or(|old| old.view.memory_resumable() != view.memory_resumable()) {
            self.memory_resume.set_enabled(view.memory_resumable());
        }
        if before
            .is_none_or(|old| old.view.forget != view.forget || old.hide_detail != face.hide_detail)
        {
            self.forget.set_enabled(view.can_forget());
            if let Some(choice) = &view.forget {
                self.forgotten
                    .set_text(menu_text(&choice.source_label(face.hide_detail)));
                self.forget_app
                    .set_text(choice.app_label().replace('&', "&&"));
            }
        }
        if before.is_none_or(|old| old.view.window != view.window) {
            self.keep_nothing.set_enabled(view.window);
        }
        if before.is_none_or(|old| old.view.foreground != view.foreground) {
            self.app.set_text(menu_text(&view.app_label()));
            self.app.set_enabled(view.can_change_app());
            self.app_timed.set_text(menu_text(&view.timed_label()));
            self.app_timed.set_enabled(view.can_pause_app());
        }
        if before.is_none_or(|old| old.update != face.update) {
            self.update.set_text(menu_text(&face.update.label()));
            self.update.set_enabled(face.update.can_act());
        }
        *shown = Some(face);
    }

    pub fn balloon(&self, title: &str, text: &str) {
        let hwnd = HWND(self.icon.window_handle());
        let Some(id) = self.shell_id.get().or_else(|| icon_id(hwnd)) else {
            log_once("could not find the tray icon, so a notice was not shown");
            return;
        };
        self.shell_id.set(Some(id));
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: id,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_INFO,
            ..Default::default()
        };
        fill(&mut data.szInfoTitle, title);
        fill(&mut data.szInfo, text);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    fn clicked(&self) -> bool {
        let mut left_clicked = false;
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            left_clicked |= matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
        }
        left_clicked
    }

    pub fn poll(&self) -> Option<TrayEvent> {
        if self.clicked() {
            return Some(TrayEvent::Command(TrayCommand::Open));
        }
        let event = MenuEvent::receiver().try_recv().ok()?;
        if event.id == *self.update.id() {
            return Some(TrayEvent::Update);
        }
        self.command_of(&event.id).map(TrayEvent::Command)
    }

    fn command_of(&self, id: &MenuId) -> Option<TrayCommand> {
        if let Some((_, app)) = self
            .resumes
            .borrow()
            .iter()
            .find(|(item, _)| id == item.id())
        {
            return Some(TrayCommand::ResumeApp(app.clone()));
        }
        if let Some((_, span)) = self.pauses.iter().find(|(item, _)| id == item.id()) {
            Some(TrayCommand::Pause(*span))
        } else if let Some((_, span)) = self.memory_pauses.iter().find(|(item, _)| id == item.id())
        {
            Some(TrayCommand::PauseMemory(*span))
        } else if id == self.resume.id() {
            Some(TrayCommand::Resume)
        } else if id == self.memory_resume.id() {
            Some(TrayCommand::ResumeMemory)
        } else if id == self.forget_item.id() {
            Some(TrayCommand::ForgetItem)
        } else if id == self.forget_app.id() {
            Some(TrayCommand::ForgetApp)
        } else if id == self.keep_nothing.id() {
            Some(TrayCommand::KeepNothing)
        } else if id == self.retry.id() {
            Some(TrayCommand::Retry)
        } else if id == self.app.id() {
            Some(TrayCommand::ChangeApp)
        } else if id == self.app_timed.id() {
            Some(TrayCommand::PauseApp)
        } else if id == self.open.id() || id == self.waiting.id() {
            Some(TrayCommand::Open)
        } else if id == self.quit.id() {
            Some(TrayCommand::Quit)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_text_escapes_ampersands() {
        assert_eq!(menu_text("Turn off in R&D"), "Turn off in R&&D");
    }
}
