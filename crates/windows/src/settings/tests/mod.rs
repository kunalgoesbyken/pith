use super::layout::Grip;
use super::model::{Effect, Model, read};
use super::*;
use crate::settings::messages::{WM_CLICKED, WM_RECORDED};
use crate::ui::{self, Theme, force_dark_theme};
use pith_core::{Chord, KeyAction, Length, MemoryKind, PauseSpan, Suggestions};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, COLOR_BTNFACE, GetDC, GetSysColor, GetUpdateRect, RDW_ALLCHILDREN, RDW_INVALIDATE,
    RDW_UPDATENOW, RedrawWindow, ReleaseDC, SRCCOPY, ValidateRect,
};
use windows::Win32::Graphics::Gdi::{GetObjectW, GetPixel, HGDIOBJ, LOGBRUSH};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    HUIANODE, UIA_CheckBoxControlTypeId, UIA_ControlTypePropertyId, UIA_RadioButtonControlTypeId,
    UIA_SelectionItemIsSelectedPropertyId, UIA_ToggleToggleStatePropertyId, UiaGetPropertyValue,
    UiaNodeFromHandle, UiaNodeRelease,
};
use windows::Win32::UI::Controls::{BST_CHECKED, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetCapture, GetFocus, ReleaseCapture, SetFocus, VK_F9, VK_SPACE,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

mod about;
mod accessible;
mod lifecycle;
mod memory;
mod model_page;
mod paint;
mod scroll;
mod words;

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

fn open(config: &Config) -> SettingsWindow {
    let overview = Overview {
        status: "Ready".into(),
        ..Overview::default()
    };
    SettingsWindow::open(config, ModelPreset::Standard, &overview).unwrap()
}

fn id_of(name: &str) -> i32 {
    read(|model| {
        let found = model
            .layout
            .controls
            .iter()
            .find(|placed| placed.item.name == name);
        found.map(|placed| placed.id)
    })
    .flatten()
    .unwrap_or_else(|| panic!("no control named {name}"))
}

fn control(window: &SettingsWindow, name: &str) -> HWND {
    unsafe { GetDlgItem(Some(window.hwnd), id_of(name)) }.unwrap_or_default()
}

fn pump(window: &SettingsWindow) {
    let mut message = MSG::default();
    while unsafe {
        PeekMessageW(
            &mut message,
            Some(window.hwnd),
            WM_APP,
            WM_CLICKED,
            PM_REMOVE,
        )
    }
    .as_bool()
    {
        unsafe { DispatchMessageW(&message) };
    }
}

fn click(window: &SettingsWindow, name: &str) {
    send(control(window, name), BM_CLICK, 0, 0);
    pump(window);
}

fn checked(window: &SettingsWindow, name: &str) -> bool {
    send(control(window, name), BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize
}

fn with_apps(apps: &[&str]) -> Config {
    Config {
        blocked_apps: apps.iter().map(|app| app.to_string()).collect(),
        ..Config::default()
    }
}

fn typed_in(window: &SettingsWindow, name: &str, text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let _ = SetWindowTextW(control(window, name), windows::core::PCWSTR(text.as_ptr()));
    }
}

fn about_lines(window: &SettingsWindow, lines: &[&str]) {
    let overview = Overview {
        about: AboutView {
            lines: lines.iter().map(|line| line.to_string()).collect(),
            noticed: Vec::new(),
        },
        ..Overview::default()
    };
    window.refresh(&Config::default(), &overview);
}

struct PageText {
    page: Page,
    headings: Vec<String>,
    captions: Vec<String>,
    all: Vec<String>,
}

fn built(page: Page, config: &Config, overview: &Overview) -> layout::Layout {
    let mut model = Model::new(
        (config, ModelPreset::Standard),
        overview,
        (Theme::detect(), ui::Scale(96)),
        layout::DEFAULT_CLIENT,
    );
    model.page = page;
    layout::build(&model)
}

fn texts_of(page: Page, layout: &layout::Layout) -> PageText {
    let mut text = PageText {
        page,
        headings: Vec::new(),
        captions: Vec::new(),
        all: Vec::new(),
    };
    for block in &layout.blocks {
        match block {
            layout::Block::Title(_, line)
            | layout::Block::Lead(_, line)
            | layout::Block::Note(_, line, _) => text.all.push(line.clone()),
            layout::Block::Heading(_, line) => {
                text.headings.push(line.clone());
                text.all.push(line.clone());
            }
            layout::Block::List(rows) => {
                for row in rows {
                    let caption = row.caption.iter().map(|(_, line, _)| line);
                    text.captions.extend(caption.clone().cloned());
                    let others = row.title.iter().map(|(_, line)| line);
                    let marks = row
                        .status
                        .iter()
                        .chain(row.value.iter())
                        .map(|(_, line)| line);
                    text.all.extend(caption.chain(others).chain(marks).cloned());
                }
            }
            layout::Block::Keys(_, columns) => {
                text.all
                    .extend(columns.iter().map(|(_, line)| line.clone()));
            }
            layout::Block::Card(_) | layout::Block::Rule(_) => {}
        }
    }
    text.all.extend(
        layout
            .controls
            .iter()
            .map(|placed| placed.item.label.clone()),
    );
    text
}

fn memory_line(kind: MemoryKind, text: &str, app: &str, title: &str) -> MemoryLine {
    MemoryLine {
        kind,
        text: text.into(),
        app: app.into(),
        title: title.into(),
        when: "today".into(),
    }
}

fn has_control(name: &str) -> bool {
    read(|model| {
        model
            .layout
            .controls
            .iter()
            .any(|placed| placed.item.name == name)
    })
    .unwrap_or(false)
}

fn by_message(button: HWND) {
    send(button, BM_CLICK, 0, 0);
}

const TOUCH_ID: usize = 0x544F_5543;

const PARKED: (i32, i32) = (-12000, 100);

#[derive(Default)]
struct Touches(Mutex<HashMap<isize, (usize, usize)>>);

impl Touches {
    fn of(&self, control: HWND) -> (usize, usize) {
        self.0
            .lock()
            .unwrap()
            .get(&(control.0 as isize))
            .copied()
            .unwrap_or_default()
    }

    fn total(&self) -> usize {
        self.0
            .lock()
            .unwrap()
            .values()
            .map(|(text, check)| text + check)
            .sum()
    }
}

unsafe extern "system" fn count_touches(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    touches: usize,
) -> LRESULT {
    let touches = unsafe { &*(touches as *const Touches) };
    let mut seen = touches.0.lock().unwrap();
    match message {
        WM_SETTEXT => seen.entry(hwnd.0 as isize).or_default().0 += 1,
        BM_SETCHECK => seen.entry(hwnd.0 as isize).or_default().1 += 1,
        _ => {}
    }
    drop(seen);
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

fn watch_every_control(window: &SettingsWindow, touches: &Touches) {
    let ids = read(|model| {
        model
            .layout
            .controls
            .iter()
            .map(|placed| placed.id)
            .collect()
    })
    .unwrap_or_else(Vec::<i32>::new);
    for id in ids {
        let control = unsafe { GetDlgItem(Some(window.hwnd), id) }.unwrap();
        unsafe {
            let _ = SetWindowSubclass(
                control,
                Some(count_touches),
                TOUCH_ID,
                touches as *const Touches as usize,
            );
        }
    }
}

fn show_parked(window: &SettingsWindow) {
    unsafe {
        let _ = SetWindowPos(
            window.hwnd,
            None,
            PARKED.0,
            PARKED.1,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(window.hwnd, SW_SHOWNOACTIVATE);
    }
    paint_everything(window);
}

fn paint_everything(window: &SettingsWindow) {
    unsafe {
        let _ = RedrawWindow(
            Some(window.hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
    }
}

fn models_overview(downloaded: &[ModelPreset], stage: ModelStage) -> Overview {
    Overview {
        models: ModelsView {
            downloaded: downloaded.to_vec(),
            partial: Vec::new(),
            stage,
            local_runtime: None,
            folder: std::path::PathBuf::new(),
        },
        ..Overview::default()
    }
}

fn list_rows(layout: &layout::Layout) -> Vec<&layout::PlacedRow> {
    layout
        .blocks
        .iter()
        .filter_map(|block| match block {
            layout::Block::List(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .collect()
}

fn downloading(done: u64) -> Overview {
    let transfer = Transfer::new(done, 397_000_000);
    models_overview(&[], ModelStage::Downloading(transfer))
}
