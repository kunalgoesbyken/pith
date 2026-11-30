use std::cell::RefCell;
use std::collections::BTreeMap;

use pith_core::{Look, render_mark};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, HICON, ICON_BIG, ICON_SMALL, SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON,
};

use super::brand;
use super::canvas::Canvas;
use super::metrics::{BASE_DPI, width};
use super::theme::Theme;

const PIXEL_BYTES: usize = 4;
const MASK_ROW_ALIGN: usize = 16;

type IconKey = (u32, u32, u32);

thread_local! {
    static ICONS: RefCell<BTreeMap<IconKey, HICON>> = const { RefCell::new(BTreeMap::new()) };
}

fn bgra(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<PIXEL_BYTES>()
        .0
        .iter()
        .flat_map(|[red, green, blue, alpha]| [*blue, *green, *red, *alpha])
        .collect()
}

fn create_icon(size: u32, look: &Look) -> Option<HICON> {
    let colors = bgra(&render_mark(size, look));
    let row = (size as usize).div_ceil(MASK_ROW_ALIGN) * (MASK_ROW_ALIGN / 8);
    let mask = vec![0u8; row * size as usize];
    unsafe {
        CreateIcon(
            None,
            size as i32,
            size as i32,
            1,
            (PIXEL_BYTES * 8) as u8,
            mask.as_ptr(),
            colors.as_ptr(),
        )
    }
    .ok()
}

pub fn window_icon(size: u32, look: Look) -> Option<HICON> {
    let key = (size, look.left.0, look.right.0);
    ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        if let Some(icon) = icons.get(&key) {
            return Some(*icon);
        }
        let icon = create_icon(size, &look)?;
        icons.insert(key, icon);
        Some(icon)
    })
}

fn icon_size(
    metric: windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX,
    dpi: u32,
) -> u32 {
    unsafe { GetSystemMetricsForDpi(metric, dpi.max(BASE_DPI)) }.max(1) as u32
}

pub fn class_icon(theme: &Theme) -> HICON {
    window_icon(icon_size(SM_CXICON, BASE_DPI), brand::app(theme)).unwrap_or_default()
}

pub fn set_window_icons(hwnd: HWND, theme: &Theme, dpi: u32) {
    let look = brand::app(theme);
    for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        let Some(icon) = window_icon(icon_size(metric, dpi), look) else {
            continue;
        };
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(kind as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
        }
    }
}

pub fn paint_mark(canvas: &Canvas, bounds: RECT, theme: &Theme) {
    let size = width(bounds) as u32;
    canvas.pixels(bounds, &render_mark(size, &brand::app(theme)));
}
