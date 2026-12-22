mod backdrop;
pub mod brand;
mod buffer;
mod canvas;
mod choice;
mod chrome;
mod control;
mod dialog;
pub mod field;
mod font;
mod format;
mod hover;
mod keycap;
mod mark;
mod metrics;
pub mod motion;
mod opaque;
mod phase;
mod shape;
mod skin;
mod slot;
mod theme;
mod widgets;
mod window;

#[cfg(test)]
pub use backdrop::while_painting;
pub use backdrop::{begin_paint, brush_reply, erase, erase_as_parent_says, painting};
#[cfg(test)]
pub use buffer::Buffer;
pub use canvas::{Align, Canvas, Text, measure, paint, paint_then, release_resources};
pub use chrome::{apply as apply_chrome, frame_size, set_caption_active, set_caption_for};
pub use control::{
    BUTTON_HEIGHT, ChipState, FOCUS_MARGIN, Look, Parent, QUIET_PAD, SLIDER_WIDTH, Seam, Surface,
    TOGGLE_HEIGHT, Tone, button_width, draw, expand, paint_backdrop, segment_width, toggle_width,
};
pub use dialog::{
    FileKind, SaveAs, choose_file, choose_folder, choose_model_file, choose_save_path,
    confirm_warning,
};
pub use format::number;
pub use hover::attach as track_hover;
pub use keycap::{
    KEYCAP_HEIGHT, KeyColumn, KeyHint, key_columns_height, key_hints, key_labels, keycaps,
    keycaps_width, paint_key_columns,
};
pub use mark::{class_icon, paint_mark, set_window_icons};
pub use metrics::{BASE_DPI, Role, S1, S2, S3, S4, S5, S6, S7, STROKE, Scale, height, rect, width};
pub use shape::Corner;
pub use skin::{focus_quietly, request_draw};
pub use slot::Slot;
#[cfg(test)]
pub use theme::colorref;
pub use theme::{Mode, Rgb, Taskbar, Theme, force_dark_theme};
pub use widgets::{NAV_PAD, chip_width, slider_fraction_at};
#[cfg(test)]
pub use window::one_window_at_a_time;
pub use window::{
    SCREEN_SHARE_PERCENT, arrow_cursor, client_rect, dpi_scale, follow_suggested_position,
    follow_suggested_rect, instance, register_class, reveal_in, wheel_to_pixels, window_class,
    work_area,
};

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{SPI_SETHIGHCONTRAST, WM_SETTINGCHANGE};
use windows::core::{PCWSTR, w};

pub fn is_theme_change(message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    if message != WM_SETTINGCHANGE {
        return false;
    }
    if lparam.0 == 0 {
        return wparam.0 == SPI_SETHIGHCONTRAST.0 as usize;
    }
    let area = PCWSTR(lparam.0 as *const u16);
    unsafe { area.as_wide() == w!("ImmersiveColorSet").as_wide() }
}
