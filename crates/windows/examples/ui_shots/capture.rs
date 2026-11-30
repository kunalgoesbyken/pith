use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::common::{bgra_to_rgba, bitmap_info, png, window_rect};

pub(crate) const OUT_DIR: &str = "target/ui-shots";

const PARKED_X: i32 = -12000;
const PARKED_Y: i32 = 100;
const FRAME_BORDER: i32 = 1;

pub(crate) fn pump() {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn composite(bgra: &mut [u8], fallback: [u8; 3]) {
    for pixel in bgra.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for (channel, base) in pixel.iter_mut().take(3).zip(fallback.iter().rev()) {
            let covered = u32::from(*channel) * alpha + u32::from(*base) * (255 - alpha);
            *channel = (covered / 255) as u8;
        }
        pixel[3] = 255;
    }
}

fn visible_bounds(hwnd: HWND) -> RECT {
    let mut bounds = RECT::default();
    let read = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut bounds as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    };
    if read.is_ok() {
        bounds
    } else {
        window_rect(hwnd)
    }
}

fn crop(bgra: &[u8], width: i32, inner: RECT) -> Vec<u8> {
    let stride = width as usize * 4;
    let (left, right) = (inner.left as usize * 4, inner.right as usize * 4);
    bgra.chunks_exact(stride)
        .skip(inner.top as usize)
        .take((inner.bottom - inner.top) as usize)
        .flat_map(|row| row[left..right].iter().copied())
        .collect()
}

pub(crate) fn save(name: &str, width: i32, height: i32, bgra: &[u8]) {
    let path = PathBuf::from(OUT_DIR).join(format!("{name}.png"));
    let mut rgba = bgra.to_vec();
    bgra_to_rgba(&mut rgba);
    std::fs::write(&path, png(width as u32, height as u32, &rgba)).unwrap();
    println!("{}", path.display());
}

fn paint_now(hwnd: HWND) {
    unsafe {
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
    }
}

const PRINT_RENDER_FULL_CONTENT: u32 = 2;

fn print_pixels(hwnd: HWND, size: (i32, i32), flags: u32) -> Vec<u8> {
    let info = bitmap_info(size.0, size.1);
    let mut bits = std::ptr::null_mut();
    unsafe {
        let dc = CreateCompatibleDC(None);
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let previous = SelectObject(dc, bitmap.into());
        let _ = PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(flags));
        let _ = GdiFlush();
        let copy =
            std::slice::from_raw_parts(bits as *const u8, (size.0 * size.1 * 4) as usize).to_vec();
        SelectObject(dc, previous);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        copy
    }
}

fn overlay_client(hwnd: HWND, rect: RECT, frame: &mut [u8], client: &[u8]) {
    let width = (rect.right - rect.left) as usize;
    let mut origin = POINT::default();
    unsafe {
        let _ = ClientToScreen(hwnd, &mut origin);
    }
    let area = client_rect(hwnd);
    let (left, top) = (
        (origin.x - rect.left) as usize,
        (origin.y - rect.top) as usize,
    );
    for row in 0..area.bottom as usize {
        let from = ((top + row) * width + left) * 4;
        let length = area.right as usize * 4;
        frame[from..from + length].copy_from_slice(&client[from..from + length]);
    }
}

pub(crate) fn capture(hwnd: HWND, name: &str, fallback: [u8; 3]) {
    pump();
    paint_now(hwnd);
    let rect = window_rect(hwnd);
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    let mut pixels = print_pixels(hwnd, size, PRINT_RENDER_FULL_CONTENT);
    let client = print_pixels(hwnd, size, 0);
    overlay_client(hwnd, rect, &mut pixels, &client);
    composite(&mut pixels, fallback);
    let frame = visible_bounds(hwnd);
    let inner = RECT {
        left: frame.left - rect.left + FRAME_BORDER,
        top: frame.top - rect.top + FRAME_BORDER,
        right: frame.right - rect.left - FRAME_BORDER,
        bottom: frame.bottom - rect.top - FRAME_BORDER,
    };
    let visible = crop(&pixels, size.0, inner);
    save(
        name,
        inner.right - inner.left,
        inner.bottom - inner.top,
        &visible,
    );
}

pub(crate) fn park(hwnd: HWND, dpi: u32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            PARKED_X,
            PARKED_Y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if dpi != 96 {
            let at = window_rect(hwnd);
            SendMessageW(
                hwnd,
                WM_DPICHANGED,
                Some(WPARAM((dpi | (dpi << 16)) as usize)),
                Some(LPARAM(&at as *const RECT as isize)),
            );
        }
    }
    pump();
}

pub(crate) fn resize(hwnd: HWND, dpi: u32, logical: (i32, i32)) {
    let scale = |value: i32| value * dpi as i32 / 96;
    let (frame, client) = (window_rect(hwnd), client_rect(hwnd));
    let extra = (
        frame.right - frame.left - client.right,
        frame.bottom - frame.top - client.bottom,
    );
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            PARKED_X,
            PARKED_Y,
            scale(logical.0) + extra.0,
            scale(logical.1) + extra.1,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    pump();
}

fn client_rect(hwnd: HWND) -> RECT {
    let mut area = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut area);
    }
    area
}
