mod render;
mod typeset;

use pith_core::{
    Drawn, Emphasis, Form, Label, PILL_FONT_PX, PillStyle, Placed, Placement, Point, Rect, Rgb,
    Scale, Scheme, Shading, Size, Surface, TextStyle, fit_cuts, inline_font_px, is_rtl, log,
};

use crate::fault::Fault;

use render::{Subject, render};
use typeset::{Font, Typesetter};

pub const DARK_BACKGROUND: Rgb = Rgb(0x1E_1E1E);

#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub work: Rect,
    pub scale: Scale,
}

fn distance_to(area: Rect, x: i32, y: i32) -> i64 {
    let dx = i64::from((area.x - x).max(0).max(x - (area.x + area.width)));
    let dy = i64::from((area.y - y).max(0).max(y - (area.y + area.height)));
    dx * dx + dy * dy
}

pub fn nearest(monitors: impl IntoIterator<Item = Monitor>, target: Rect) -> Option<Monitor> {
    let (x, y) = (target.x + target.width / 2, target.y + target.height / 2);
    monitors
        .into_iter()
        .min_by_key(|monitor| distance_to(monitor.work, x, y))
}

pub trait Monitors {
    fn compositing(&self) -> bool;
    fn work_areas(&self) -> Vec<Rect>;
    fn nearest(&self, target: Rect) -> Option<Monitor>;
}

pub trait Canvas {
    fn has_alpha(&self) -> bool;
    fn visible(&self) -> bool;
    fn present(&mut self, at: Point, size: Size, pixels: &[u32]) -> Result<(), Fault>;
    fn hide(&mut self) -> Result<(), Fault>;
}

pub trait Backdrop {
    fn sample(&self, caret: Rect, anchor: i32, rtl: bool) -> Option<Rgb>;
}

pub trait Presenter {
    fn show(
        &mut self,
        cuts: &[String],
        placement: Placement,
        style: &TextStyle,
        field: Option<Rect>,
    ) -> Drawn;
    fn hide(&mut self);
}

struct Shot<'a> {
    label: &'a Label,
    form: Form,
    font: Font<'a>,
    placed: Placed,
    monitor: Monitor,
    color: Option<Rgb>,
    translucent: bool,
}

pub struct Overlay {
    canvas: Box<dyn Canvas>,
    monitors: Box<dyn Monitors>,
    backdrop: Box<dyn Backdrop>,
    typesetter: Typesetter,
    background: Rgb,
    opacity: u8,
}

impl Overlay {
    pub fn new(
        canvas: Box<dyn Canvas>,
        monitors: Box<dyn Monitors>,
        backdrop: Box<dyn Backdrop>,
        opacity: u8,
    ) -> Self {
        Self {
            canvas,
            monitors,
            backdrop,
            typesetter: Typesetter::new(),
            background: Rgb::WHITE,
            opacity,
        }
    }
}

impl Presenter for Overlay {
    fn hide(&mut self) {
        if let Err(error) = self.canvas.hide() {
            log(&format!("overlay hide failed: {error}"));
        }
    }

    fn show(
        &mut self,
        cuts: &[String],
        placement: Placement,
        style: &TextStyle,
        field: Option<Rect>,
    ) -> Drawn {
        let translucent = self.canvas.has_alpha() && self.monitors.compositing();
        let form = Form::of(placement, translucent);
        let Some(monitor) = self.monitors.nearest(form.target()) else {
            self.hide();
            return Drawn::Nothing;
        };
        let font = Self::font(form, style, monitor);
        let measure = |segment: &str| self.typesetter.measure(&font, segment);
        let surface = Surface {
            work: monitor.work,
            scale: monitor.scale,
            field,
            line_height: font.line_height(),
            measure: &measure,
            elevated: translucent,
            keycap: None,
        };
        let labels: Vec<Label> = cuts.iter().map(|text| Label::cut(text)).collect();
        let Some((index, placed)) = fit_cuts(&labels, form, &surface) else {
            self.hide();
            return Drawn::Nothing;
        };
        if !self.canvas.visible() {
            self.sample(form, &labels[index].text);
        }
        let shot = Shot {
            label: &labels[index],
            form,
            font,
            placed,
            monitor,
            color: style.color,
            translucent,
        };
        match self.present(&shot) {
            Ok(()) => Drawn::Shown(index),
            Err(error) => {
                log(&format!("overlay failed: {error}"));
                self.hide();
                Drawn::Nothing
            }
        }
    }
}

impl Overlay {
    fn font<'a>(form: Form, style: &'a TextStyle, monitor: Monitor) -> Font<'a> {
        match form {
            Form::Ghost(caret) => Font {
                family: style.family.as_deref(),
                px: inline_font_px(caret, style, monitor.scale),
            },
            Form::UnderCaret(_) | Form::UnderField(_) => Font {
                family: None,
                px: monitor.scale.size(PILL_FONT_PX).round() as i32,
            },
        }
    }

    fn sample(&mut self, form: Form, text: &str) {
        let rtl = is_rtl(text);
        self.background = self
            .backdrop
            .sample(form.target(), form.anchor(rtl), rtl)
            .unwrap_or(Rgb::WHITE);
    }

    fn present(&mut self, shot: &Shot) -> Result<(), Fault> {
        let Shot {
            label,
            form,
            font,
            placed,
            monitor,
            color,
            translucent,
        } = shot;
        let measure = |segment: &str| self.typesetter.measure(font, segment);
        let text = &label.text;
        let emphasis = Emphasis::of(
            text,
            &label.strong,
            placed,
            is_rtl(text),
            font.line_height(),
            &measure,
        );
        let shading = Shading::for_form(
            *form,
            *color,
            self.background,
            self.opacity,
            PillStyle::of(Scheme::over(self.background)),
            placed,
            monitor.scale,
        );
        let pixels = render(
            &self.typesetter,
            &Subject {
                text,
                font: *font,
                placed,
                emphasis: &emphasis,
                shading: &shading,
            },
            (!translucent).then_some(self.background),
        );
        self.canvas
            .present(placed.destination, placed.size, &pixels)
    }
}
