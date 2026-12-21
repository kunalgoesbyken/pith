use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use pith_core::log;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
    D2D1_BITMAP_PROPERTIES, D2D1_DASH_STYLE_DASH, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory,
    ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{HDC, IntersectRect, InvalidateRect, WindowFromDC};
use windows::core::{BOOL, PCWSTR, w};
use windows_numerics::Matrix3x2;

use super::buffer::Buffer;
use super::metrics::{BASE_DPI, Role, STROKE, Scale, Typeface, height, width};
use super::shape::{Corner, Shape};
use super::theme::Rgb;

const TRANSPARENT: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};
const UNBOUNDED: f32 = 1.0e6;
const DASH_MITER_LIMIT: f32 = 10.0;

type FormatKey = (Role, u32, Align, bool);

#[derive(Clone)]
struct Resources {
    dwrite: IDWriteFactory,
    target: ID2D1DCRenderTarget,
    dash: ID2D1StrokeStyle,
    families: [PCWSTR; Typeface::ALL.len()],
    formats: Rc<RefCell<HashMap<FormatKey, IDWriteTextFormat>>>,
}

impl Resources {
    fn family(&self, typeface: Typeface) -> PCWSTR {
        self.families[typeface as usize]
    }
}

fn candidates(typeface: Typeface) -> [PCWSTR; 3] {
    match typeface {
        Typeface::Sans => [w!("Segoe UI Variable Text"), w!("Segoe UI"), w!("Segoe UI")],
        Typeface::Small => [
            w!("Segoe UI Variable Small"),
            w!("Segoe UI Variable Text"),
            w!("Segoe UI"),
        ],
        Typeface::Serif => [w!("Sitka Display"), w!("Georgia"), w!("Georgia")],
        Typeface::Icons => [
            w!("Segoe Fluent Icons"),
            w!("Segoe MDL2 Assets"),
            w!("Segoe MDL2 Assets"),
        ],
    }
}

thread_local! {
    static RESOURCES: RefCell<Option<Resources>> = const { RefCell::new(None) };
    static HOST: RefCell<Option<(Canvas, (i32, i32))>> = const { RefCell::new(None) };
}

fn installed(dwrite: &IDWriteFactory, family: PCWSTR) -> bool {
    let mut collection = None;
    let mut index = 0u32;
    let mut exists = BOOL(0);
    unsafe {
        dwrite.GetSystemFontCollection(&mut collection, false).ok();
        collection
            .and_then(|fonts| fonts.FindFamilyName(family, &mut index, &mut exists).ok())
            .is_some()
            && exists.as_bool()
    }
}

fn create_resources() -> windows::core::Result<Resources> {
    unsafe {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: BASE_DPI as f32,
            dpiY: BASE_DPI as f32,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let target = d2d.CreateDCRenderTarget(&properties)?;
        let dash = d2d.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                dashStyle: D2D1_DASH_STYLE_DASH,
                miterLimit: DASH_MITER_LIMIT,
                ..Default::default()
            },
            None,
        )?;
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let families = Typeface::ALL.map(|typeface| {
            let options = candidates(typeface);
            let [.., last] = options;
            options
                .into_iter()
                .find(|family| installed(&dwrite, *family))
                .unwrap_or(last)
        });
        Ok(Resources {
            dwrite,
            target,
            dash,
            families,
            formats: Rc::default(),
        })
    }
}

fn with_resources<R>(work: impl FnOnce(&Resources) -> R) -> Option<R> {
    RESOURCES.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = create_resources().ok();
        }
        slot.as_ref().map(work)
    })
}

fn resources() -> Option<Resources> {
    with_resources(Clone::clone)
}

pub fn release_resources() {
    RESOURCES.with(|cell| cell.borrow_mut().take());
}

pub fn family_name(typeface: Typeface) -> Vec<u16> {
    with_resources(|resources| unsafe { resources.family(typeface).as_wide().to_vec() })
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Start,
    Center,
    End,
}

impl Align {
    fn dwrite(self) -> DWRITE_TEXT_ALIGNMENT {
        match self {
            Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    pub role: Role,
    pub color: Rgb,
    pub align: Align,
    pub wrap: bool,
}

impl Text {
    pub fn new(role: Role, color: Rgb) -> Self {
        Self {
            role,
            color,
            align: Align::Start,
            wrap: false,
        }
    }

    pub fn aligned(self, align: Align) -> Self {
        Self { align, ..self }
    }

    pub fn wrapping(self) -> Self {
        Self { wrap: true, ..self }
    }
}

#[derive(Clone)]
pub struct Canvas {
    resources: Resources,
    brush: ID2D1SolidColorBrush,
    scale: Scale,
}

fn float_rect(bounds: RECT) -> D2D_RECT_F {
    D2D_RECT_F {
        left: bounds.left as f32,
        top: bounds.top as f32,
        right: bounds.right as f32,
        bottom: bounds.bottom as f32,
    }
}

fn rounded(shape: Shape, inset: f32) -> D2D1_ROUNDED_RECT {
    let mut rect = float_rect(shape.bounds);
    rect.left += inset;
    rect.top += inset;
    rect.right -= inset;
    rect.bottom -= inset;
    let radius = (shape.radius - inset).max(0.0);
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    }
}

impl Canvas {
    pub fn clear(&self, color: Rgb) {
        let color = super::theme::d2d(color);
        unsafe { self.resources.target.Clear(Some(&color)) };
    }

    fn paint_with(&self, color: Rgb) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&super::theme::d2d(color)) };
        &self.brush
    }

    pub fn fill(&self, bounds: RECT, color: Rgb) {
        unsafe {
            self.resources
                .target
                .FillRectangle(&float_rect(bounds), self.paint_with(color));
        }
    }

    pub fn shape(&self, bounds: RECT, corner: Corner) -> Shape {
        Shape::new(self.scale, bounds, corner)
    }

    pub fn fill_shape(&self, shape: Shape, color: Rgb) {
        unsafe {
            self.resources
                .target
                .FillRoundedRectangle(&rounded(shape, 0.0), self.paint_with(color));
        }
    }

    pub fn stroke_shape(&self, shape: Shape, color: Rgb, thickness: i32) {
        let half = thickness as f32 / 2.0;
        unsafe {
            self.resources.target.DrawRoundedRectangle(
                &rounded(shape, half),
                self.paint_with(color),
                thickness as f32,
                None,
            );
        }
    }

    pub fn dash_shape(&self, shape: Shape, color: Rgb, thickness: i32) {
        let half = thickness as f32 / 2.0;
        unsafe {
            self.resources.target.DrawRoundedRectangle(
                &rounded(shape, half),
                self.paint_with(color),
                thickness as f32,
                Some(&self.resources.dash),
            );
        }
    }

    pub fn card(&self, shape: Shape, fill: Rgb, stroke: Rgb) {
        self.fill_shape(shape, fill);
        self.stroke_shape(shape, stroke, self.scale.px(STROKE));
    }

    pub fn pixels(&self, bounds: RECT, rgba: &[u8]) {
        let (across, down) = (
            width(bounds).max(0) as usize,
            height(bounds).max(0) as usize,
        );
        if rgba.len() != across * down * 4 {
            return;
        }
        let (across, down) = (across as u32, down as u32);
        let premultiplied: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|[red, green, blue, alpha]| {
                let weigh =
                    |channel: u8| ((u32::from(channel) * u32::from(*alpha) + 127) / 255) as u8;
                [weigh(*blue), weigh(*green), weigh(*red), *alpha]
            })
            .collect();
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: BASE_DPI as f32,
            dpiY: BASE_DPI as f32,
        };
        let target = &self.resources.target;
        unsafe {
            let Ok(bitmap) = target.CreateBitmap(
                D2D_SIZE_U {
                    width: across,
                    height: down,
                },
                Some(premultiplied.as_ptr().cast()),
                across * 4,
                &properties,
            ) else {
                return;
            };
            target.DrawBitmap(
                &bitmap,
                Some(&float_rect(bounds)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
            );
        }
    }

    pub fn host(&self, origin: (i32, i32), work: impl FnOnce()) {
        let previous = HOST.replace(Some((self.clone(), origin)));
        work();
        HOST.set(previous);
    }

    fn placed(&self, origin: (i32, i32), size: (i32, i32), draw: impl FnOnce(&Canvas)) {
        let target = &self.resources.target;
        let (x, y) = (origin.0 as f32, origin.1 as f32);
        unsafe { target.SetTransform(&Matrix3x2::translation(x, y)) };
        self.clipped(
            RECT {
                left: 0,
                top: 0,
                right: size.0,
                bottom: size.1,
            },
            || draw(self),
        );
        unsafe { target.SetTransform(&Matrix3x2::identity()) };
    }

    pub fn clipped(&self, bounds: RECT, draw: impl FnOnce()) {
        let target = &self.resources.target;
        unsafe { target.PushAxisAlignedClip(&float_rect(bounds), D2D1_ANTIALIAS_MODE_ALIASED) };
        draw();
        unsafe { target.PopAxisAlignedClip() };
    }

    pub fn text(&self, bounds: RECT, text: &str, style: Text) {
        let Some(format) = format(&self.resources, self.scale, style) else {
            return;
        };
        let content: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.resources.target.DrawText(
                &content,
                &format,
                &float_rect(bounds),
                self.paint_with(style.color),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

fn format(resources: &Resources, scale: Scale, style: Text) -> Option<IDWriteTextFormat> {
    let size = scale.size(style.role.size());
    let key = (style.role, size.to_bits(), style.align, style.wrap);
    if let Some(cached) = resources.formats.borrow().get(&key) {
        return Some(cached.clone());
    }
    let format = build_format(resources, size, style)?;
    resources.formats.borrow_mut().insert(key, format.clone());
    Some(format)
}

fn build_format(resources: &Resources, size: f32, style: Text) -> Option<IDWriteTextFormat> {
    unsafe {
        let format = resources
            .dwrite
            .CreateTextFormat(
                resources.family(style.role.typeface()),
                None,
                DWRITE_FONT_WEIGHT(style.role.weight()),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )
            .ok()?;
        let _ = format.SetTextAlignment(style.align.dwrite());
        if style.wrap {
            let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            return Some(format);
        }
        let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            ..Default::default()
        };
        if let Ok(sign) = resources.dwrite.CreateEllipsisTrimmingSign(&format) {
            let _ = format.SetTrimming(&trimming, &sign);
        }
        Some(format)
    }
}

pub fn measure(scale: Scale, text: &str, style: Text, max_width: i32) -> (i32, i32) {
    with_resources(|resources| {
        let Some(format) = format(resources, scale, style) else {
            return (0, 0);
        };
        let content: Vec<u16> = text.encode_utf16().collect();
        let limit = if style.wrap {
            max_width as f32
        } else {
            UNBOUNDED
        };
        unsafe {
            let Ok(layout) = resources
                .dwrite
                .CreateTextLayout(&content, &format, limit, UNBOUNDED)
            else {
                return (0, 0);
            };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut metrics);
            (
                metrics.widthIncludingTrailingWhitespace.ceil() as i32,
                metrics.height.ceil() as i32,
            )
        }
    })
    .unwrap_or_default()
}

const MAX_RETRIES: u32 = 3;

static FAILED_PAINTS: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static IN_A_ROW: Cell<u32> = const { Cell::new(0) };
}

fn try_paint(
    hdc: HDC,
    (bounds, damage): (RECT, RECT),
    scale: Scale,
    (draw, then): (impl FnOnce(&Canvas), impl FnOnce(HDC)),
) -> Result<(), &'static str> {
    let size = (width(bounds), height(bounds));
    let buffer = Buffer::new(size).ok_or("no bitmap for the paint")?;
    let resources = resources().ok_or("no drawing resources")?;
    unsafe {
        let area = RECT {
            left: 0,
            top: 0,
            right: size.0,
            bottom: size.1,
        };
        resources
            .target
            .BindDC(buffer.memory, &area)
            .map_err(|_| "the drawing target could not use the bitmap")?;
        let brush = resources
            .target
            .CreateSolidColorBrush(&TRANSPARENT, None)
            .map_err(|_| "no brush")?;
        resources.target.BeginDraw();
        let target = resources.target.clone();
        let canvas = Canvas {
            resources,
            brush,
            scale,
        };
        canvas.clipped(damage, || draw(&canvas));
        target
            .EndDraw(None, None)
            .map_err(|_| "the drawing did not finish")?;
    }
    then(buffer.memory);
    buffer.copy_to(hdc, (bounds.left, bounds.top));
    Ok(())
}

pub fn paint(hdc: HDC, bounds: RECT, scale: Scale, backdrop: Rgb, draw: impl FnOnce(&Canvas)) {
    if width(bounds) <= 0 || height(bounds) <= 0 {
        return;
    }
    if let Some((host, origin)) = HOST.with_borrow(Clone::clone) {
        let at = (origin.0 + bounds.left, origin.1 + bounds.top);
        let canvas = Canvas { scale, ..host };
        canvas.placed(at, (width(bounds), height(bounds)), draw);
        return;
    }
    paint_then(hdc, (bounds, bounds), scale, backdrop, (draw, |_| {}));
}

pub fn paint_then(
    hdc: HDC,
    (bounds, damage): (RECT, RECT),
    scale: Scale,
    backdrop: Rgb,
    drawing: (impl FnOnce(&Canvas), impl FnOnce(HDC)),
) {
    if width(bounds) <= 0 || height(bounds) <= 0 {
        return;
    }
    let mut visible = RECT::default();
    if !unsafe { IntersectRect(&mut visible, &damage, &bounds) }.as_bool() {
        return;
    }
    let local = RECT {
        left: visible.left - bounds.left,
        top: visible.top - bounds.top,
        right: visible.right - bounds.left,
        bottom: visible.bottom - bounds.top,
    };
    let Err(reason) = try_paint(hdc, (bounds, local), scale, drawing) else {
        IN_A_ROW.set(0);
        return;
    };
    release_resources();
    super::backdrop::fill(hdc, bounds, backdrop);
    let failures = FAILED_PAINTS.fetch_add(1, Ordering::Relaxed) + 1;
    if failures.is_power_of_two() {
        log(&format!(
            "a paint failed and was filled flat: {reason} (failure {failures})"
        ));
    }
    let in_a_row = IN_A_ROW.get() + 1;
    IN_A_ROW.set(in_a_row);
    if in_a_row <= MAX_RETRIES {
        let window = unsafe { WindowFromDC(hdc) };
        if !window.is_invalid() {
            unsafe {
                let _ = InvalidateRect(Some(window), None, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Gdi::GetPixel;

    use super::*;
    use crate::ui::theme::colorref;

    const IMPOSSIBLE_SIDE: i32 = 40_000;

    #[test]
    fn a_paint_that_cannot_get_its_bitmap_fills_the_backdrop_and_never_runs_the_drawing() {
        let target = Buffer::new((8, 8)).unwrap();
        let backdrop = Rgb(0x25221E);
        let area = RECT {
            left: 0,
            top: 0,
            right: IMPOSSIBLE_SIDE,
            bottom: IMPOSSIBLE_SIDE,
        };
        paint(target.memory, area, Scale(BASE_DPI), backdrop, |_| {
            panic!("the drawing must not run without a bitmap")
        });
        assert_eq!(
            unsafe { GetPixel(target.memory, 1, 1) }.0,
            colorref(backdrop).0
        );
    }
}
