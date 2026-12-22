use pith_core::{
    Config, KeyAction, Model as Stage, ModelPreset, Tidied, TrayCommand, available_cores,
    readable_opacity,
};
use windows::Win32::Foundation::POINT;

use super::controls::Spec;
use super::layout::{Bar, Class, Grip, Hit, Layout};
use super::page::Page;
use super::{Overview, UiEvent};
use crate::host::rival::Rival;
use crate::ui::{Rgb, Scale, Slot, Surface, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Idle,
    Scrolled,
    Restyled,
    Grabbed,
}

#[derive(Debug)]
pub struct Model {
    pub theme: Theme,
    pub scale: Scale,
    pub viewport: (i32, i32),
    pub config: Config,
    pub overview: Overview,
    pub recommended: ModelPreset,
    pub cores: usize,
    pub page: Page,
    pub scroll: i32,
    pub room: i32,
    pub grip: Grip,
    pub recording: Option<(KeyAction, usize)>,
    pub notice: Option<String>,
    pub list_page: usize,
    pub memory_query: String,
    pub review: Option<Tidied>,
    pub preview: Option<u8>,
    pub rival: Option<Rival>,
    pub layout: Layout,
    pub live: Live,
}

#[derive(Debug, Default)]
pub struct Live {
    pub page: Page,
    pub controls: Vec<(i32, Class)>,
    pub texts: Vec<(i32, String)>,
    pub specs: Vec<Spec>,
}

thread_local! {
    static STATE: Slot<Model> = const { Slot::new() };
}

pub fn install(model: Model) {
    STATE.with(|slot| slot.install(model));
}

pub fn clear() {
    STATE.with(Slot::clear);
}

pub fn read<R>(view: impl FnOnce(&Model) -> R) -> Option<R> {
    STATE.with(|slot| slot.read(view))
}

pub fn update<R>(change: impl FnOnce(&mut Model) -> R) -> Option<R> {
    STATE.with(|slot| slot.update(change))
}

impl Model {
    pub fn new(
        (config, recommended): (&Config, ModelPreset),
        overview: &Overview,
        (theme, scale): (Theme, Scale),
        viewport: (i32, i32),
    ) -> Self {
        Self {
            theme,
            scale,
            viewport,
            config: config.clone(),
            overview: overview.clone(),
            recommended,
            cores: available_cores(),
            page: Page::Home,
            scroll: 0,
            room: 0,
            grip: Grip::Rest,
            recording: None,
            notice: None,
            list_page: 0,
            memory_query: String::new(),
            review: None,
            preview: None,
            rival: None,
            layout: Layout::default(),
            live: Live::default(),
        }
    }

    pub fn refresh(&mut self, config: &Config, overview: &Overview) -> bool {
        let unchanged = self.config == *config && self.overview == *overview;
        if unchanged {
            return false;
        }
        self.config = config.clone();
        self.overview = overview.clone();
        true
    }

    pub fn opacity_floor(&self) -> u8 {
        let palette = &self.theme.palette;
        readable_opacity(Some(palette.text), palette.field)
    }

    pub fn opacity(&self) -> u8 {
        self.preview
            .unwrap_or(self.config.ghost_opacity)
            .max(self.opacity_floor())
    }

    pub fn go(&mut self, page: Page) -> bool {
        let moved = self.page != page;
        self.page = page;
        self.scroll = 0;
        self.recording = None;
        self.notice = None;
        self.list_page = 0;
        self.memory_query.clear();
        self.review = None;
        moved
    }

    pub fn search(&mut self, query: String) -> bool {
        let changed = self.memory_query != query;
        self.memory_query = query;
        self.list_page = 0;
        changed
    }

    pub fn scroll_by(&mut self, by: i32) -> bool {
        let next = self.scroll.saturating_add(by).clamp(0, self.room);
        let moved = next != self.scroll;
        self.scroll = next;
        moved
    }

    pub fn scroll_to(&mut self, offset: i32) -> bool {
        self.scroll_by(offset.saturating_sub(self.scroll))
    }

    fn extent(&self) -> i32 {
        self.room + self.viewport.1
    }

    pub fn bar(&self) -> Option<Bar> {
        Bar::new(self.scale, self.viewport, self.extent())
    }

    fn set_grip(&mut self, grip: Grip) -> Effect {
        if self.grip == grip {
            return Effect::Idle;
        }
        self.grip = grip;
        Effect::Restyled
    }

    fn scrolled(moved: bool) -> Effect {
        if moved {
            Effect::Scrolled
        } else {
            Effect::Idle
        }
    }

    pub fn pointer_moved(&mut self, at: POINT) -> Effect {
        let Some(bar) = self.bar() else {
            return self.set_grip(Grip::Rest);
        };
        match self.grip {
            Grip::Held { grab, from, extent } => {
                let (grab, from) = if extent == self.extent() {
                    (grab, from)
                } else {
                    (at.y - bar.thumb(self.scroll).top, self.scroll)
                };
                self.grip = Grip::Held {
                    grab,
                    from,
                    extent: self.extent(),
                };
                Self::scrolled(self.scroll_to(bar.drag(from, at.y - grab)))
            }
            _ => self.hover_at(at),
        }
    }

    pub fn hover_at(&mut self, at: POINT) -> Effect {
        if self.grip.is_held() {
            return Effect::Idle;
        }
        let over = self
            .bar()
            .is_some_and(|bar| bar.hit(self.scroll, at) == Some(Hit::Thumb));
        self.set_grip(if over { Grip::Hot } else { Grip::Rest })
    }

    pub fn pointer_left(&mut self) -> Effect {
        if self.grip.is_held() {
            return Effect::Idle;
        }
        self.set_grip(Grip::Rest)
    }

    pub fn pressed(&mut self, at: POINT) -> Effect {
        let Some(bar) = self.bar() else {
            return Effect::Idle;
        };
        match bar.hit(self.scroll, at) {
            Some(Hit::Thumb) => {
                self.grip = Grip::Held {
                    grab: at.y - bar.thumb(self.scroll).top,
                    from: self.scroll,
                    extent: self.extent(),
                };
                Effect::Grabbed
            }
            Some(Hit::Above) => Self::scrolled(self.scroll_by(-bar.page())),
            Some(Hit::Below) => Self::scrolled(self.scroll_by(bar.page())),
            None => Effect::Idle,
        }
    }

    pub fn released(&mut self, at: Option<POINT>) -> bool {
        if !self.grip.is_held() {
            return false;
        }
        self.grip = Grip::Rest;
        if let Some(at) = at {
            self.pointer_moved(at);
        }
        true
    }

    pub fn fit(&mut self, content_height: i32) -> bool {
        self.room = (content_height - self.viewport.1).max(0);
        self.scroll_by(0)
    }

    pub fn surface(&self, backdrop: Rgb) -> Surface {
        Surface {
            theme: self.theme,
            scale: self.scale,
            backdrop,
        }
    }

    pub fn absorb(&mut self, event: &UiEvent) {
        match event {
            UiEvent::Apply(setting) => {
                let before = self.config.clone();
                setting.apply(&mut self.config);
                if !before.same_backend(&self.config, self.recommended) {
                    self.overview.models.stage = Stage::Loading;
                }
            }
            UiEvent::Command(TrayCommand::Retry)
                if matches!(self.overview.models.stage, Stage::Failed(_)) =>
            {
                self.overview.models.stage = Stage::Loading
            }
            UiEvent::StartWithWindows(on) => self.overview.start_with_windows = *on,
            UiEvent::SaveAbout(text) => self.overview.about.lines = Tidied::typed(text).lines,
            _ => {}
        }
    }
}
