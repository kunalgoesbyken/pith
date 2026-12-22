mod anchored;
mod compose;
mod face;
mod fade;
mod hint;
mod inline;
mod pill;
#[cfg(feature = "testing")]
mod preview;
mod raster;
mod scene;
mod screen;
mod window;

use pith_core::{
    Drawn, Form, Label, Placed, Placement, Rect, Rgb, TextStyle, inline_anchor, log_once,
};

use compose::{Request, compose, render};
use inline::Backdrop;
use scene::Frame;
use screen::{Monitor, ScreenDc, focused_field, sample_background};
use window::{LISTENING_CLASS, Layered, SOURCE_CLASS};

#[cfg(feature = "testing")]
pub use preview::{Picture, Sample, preview};
pub(crate) use window::set_capture_exclusion;
pub use window::{LISTENING_CLASS as INDICATOR_CLASS, OVERLAY_CLASS};

use crate::host::appearance::Appearance;

fn show_label(
    window: &mut Layered,
    text: &str,
    placement: Placement,
    (appearance, backdrop): (Appearance, Backdrop),
) {
    let label = Label {
        text: text.to_string(),
        strong: 0..0,
    };
    let request = Request {
        labels: std::slice::from_ref(&label),
        placement,
        text: &TextStyle::default(),
        theme: appearance.theme,
        key_hint: None,
    };
    let screen = ScreenDc::get();
    let monitor = Monitor::nearest(Form::of(placement, true).target());
    let drawn = compose(&request, monitor, &screen, None, |frame, placed, _| {
        render(frame, &request, placed, backdrop).map(|(raster, destination)| {
            window.present(frame.screen, &raster, destination, appearance.animated);
        })
    })
    .flatten();
    if drawn.is_none() {
        window.hide();
    }
}

pub struct Overlay {
    window: Layered,
    chip: Layered,
    indicator: Layered,
    shown: Option<Rect>,
    background: Rgb,
    appearance: Appearance,
    opacity: u8,
}

impl Overlay {
    pub fn create(
        opacity: u8,
        appearance: Appearance,
        hide_from_capture: bool,
    ) -> windows::core::Result<Self> {
        let mut indicator = Layered::create(LISTENING_CLASS)?;
        indicator.hide_from_capture(true);
        let mut overlay = Self {
            window: Layered::create(OVERLAY_CLASS)?,
            chip: Layered::create(SOURCE_CLASS)?,
            indicator,
            shown: None,
            background: Rgb::WHITE,
            appearance,
            opacity,
        };
        overlay.set_hide_from_capture(hide_from_capture);
        Ok(overlay)
    }

    pub fn set_hide_from_capture(&mut self, hidden: bool) {
        self.window.hide_from_capture(hidden);
        self.chip.hide_from_capture(hidden);
    }

    pub fn set_opacity(&mut self, opacity: u8) {
        self.opacity = opacity;
    }

    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.appearance = appearance;
    }

    pub fn show(
        &mut self,
        cuts: &[String],
        placement: Placement,
        style: &TextStyle,
        key_hint: Option<&str>,
        source: Option<&str>,
        field: Option<Rect>,
    ) -> Drawn {
        let labels: Vec<Label> = cuts.iter().map(|text| Label::cut(text)).collect();
        let drawn = self.draw(&labels, placement, style, key_hint, field);
        match (drawn, source, self.shown) {
            (Drawn::Shown(_), Some(text), Some(anchor)) => self.attach(text, anchor),
            _ => self.chip.hide(),
        }
        drawn
    }

    fn attach(&mut self, text: &str, anchor: Rect) {
        let backdrop = self.backdrop();
        show_label(
            &mut self.chip,
            text,
            Placement::Anchored(anchor),
            (self.appearance, backdrop),
        );
    }

    pub fn listen(&mut self, text: &str, placement: Option<Placement>) {
        let backdrop = self.backdrop();
        match placement {
            Some(Placement::Inline(caret)) => show_label(
                &mut self.indicator,
                text,
                Placement::BelowCaret(caret),
                (self.appearance, backdrop),
            ),
            Some(other) => show_label(
                &mut self.indicator,
                text,
                other,
                (self.appearance, backdrop),
            ),
            None => self.indicator.hide(),
        }
    }

    fn backdrop(&self) -> Backdrop {
        Backdrop {
            color: self.background,
            opacity: self.opacity,
        }
    }

    pub fn stop_listening(&mut self) {
        self.indicator.hide();
    }

    pub fn offer(&mut self, label: &Label, placement: Placement, source: Option<&str>) -> Drawn {
        self.chip.hide();
        let placement = match placement {
            Placement::Inline(caret) => Placement::BelowCaret(caret),
            other => other,
        };
        let drawn = self.draw(
            std::slice::from_ref(label),
            placement,
            &TextStyle::default(),
            None,
            None,
        );
        if let (Drawn::Shown(_), Some(text), Some(anchor)) = (drawn, source, self.shown) {
            self.attach(text, anchor);
        }
        drawn
    }

    fn draw(
        &mut self,
        labels: &[Label],
        placement: Placement,
        style: &TextStyle,
        key_hint: Option<&str>,
        field: Option<Rect>,
    ) -> Drawn {
        self.shown = None;
        let request = Request {
            labels,
            placement,
            text: style,
            theme: self.appearance.theme,
            key_hint,
        };
        let screen = ScreenDc::get();
        let monitor = Monitor::nearest(Form::of(placement, true).target());
        compose(
            &request,
            monitor,
            &screen,
            field.or_else(focused_field),
            |frame, placed, index| self.present(frame, &request, placed, index),
        )
        .unwrap_or_else(|| {
            log_once("could not draw the suggestion: no room for it on this screen");
            self.window.hide();
            Drawn::Nothing
        })
    }

    pub fn hide(&mut self) {
        self.window.hide();
        self.chip.hide();
        self.shown = None;
    }

    fn capture(&mut self, frame: &Frame, placement: Placement) {
        if self.window.visible() {
            return;
        }
        if let Placement::Inline(caret) = placement {
            let anchor = inline_anchor(caret, frame.rtl);
            self.background = sample_background(frame.screen, caret, anchor, frame.rtl);
        }
    }

    fn present(&mut self, frame: &Frame, request: &Request, placed: Placed, index: usize) -> Drawn {
        self.capture(frame, request.placement);
        let backdrop = Backdrop {
            color: self.background,
            opacity: self.opacity,
        };
        let anchor = Rect {
            x: placed.destination.x + placed.margin,
            y: placed.destination.y + placed.margin,
            width: placed.size.width - 2 * placed.margin,
            height: placed.size.height - 2 * placed.margin,
        };
        match render(frame, request, placed, backdrop) {
            Some((raster, destination)) => {
                let animated = self.appearance.animated;
                self.window
                    .present(frame.screen, &raster, destination, animated);
                self.shown = Some(anchor);
                Drawn::Shown(index)
            }
            None => {
                log_once("could not draw the suggestion: no bitmap for it");
                self.window.hide();
                Drawn::Nothing
            }
        }
    }
}
