use std::sync::{Arc, Mutex, PoisonError};

use pith_core::{BASE_DPI, Point, Rect, Scale, Size};

use crate::overlay::{Monitor, nearest};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenInfo {
    pub frame: Area,
    pub visible: Area,
    pub factor: f64,
}

#[derive(Debug, PartialEq)]
pub struct Space {
    works: Vec<Area>,
    factor: f64,
    primary_height: f64,
}

impl Default for Space {
    fn default() -> Self {
        Self {
            works: Vec::new(),
            factor: 1.0,
            primary_height: 0.0,
        }
    }
}

impl Space {
    pub fn from_screens(screens: &[ScreenInfo]) -> Self {
        let Some(primary) = screens.first() else {
            return Self::default();
        };
        let primary_height = primary.frame.height;
        Self {
            works: screens
                .iter()
                .map(|screen| Area {
                    y: primary_height - screen.visible.y - screen.visible.height,
                    ..screen.visible
                })
                .collect(),
            factor: screens
                .iter()
                .map(|screen| screen.factor)
                .fold(1.0, f64::max),
            primary_height,
        }
    }

    pub fn factor(&self) -> f64 {
        self.factor
    }

    pub fn pixels(&self, area: Area) -> Rect {
        let scaled = |value: f64| (value * self.factor).round() as i32;
        Rect {
            x: scaled(area.x),
            y: scaled(area.y),
            width: scaled(area.width),
            height: scaled(area.height),
        }
    }

    pub fn works(&self) -> Vec<Rect> {
        self.works.iter().map(|area| self.pixels(*area)).collect()
    }

    pub fn nearest(&self, target: Rect) -> Option<Monitor> {
        let scale = Scale((f64::from(BASE_DPI) * self.factor).round() as u32);
        nearest(
            self.works().into_iter().map(|work| Monitor { work, scale }),
            target,
        )
    }

    pub fn cocoa_frame(&self, at: Point, size: Size) -> Area {
        let (width, height) = (
            f64::from(size.width) / self.factor,
            f64::from(size.height) / self.factor,
        );
        Area {
            x: f64::from(at.x) / self.factor,
            y: self.primary_height - f64::from(at.y) / self.factor - height,
            width,
            height,
        }
    }
}

#[derive(Clone, Default)]
pub struct Geometry(Arc<Mutex<Arc<Space>>>);

impl Geometry {
    pub fn set(&self, space: Space) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(space);
    }

    pub fn get(&self) -> Arc<Space> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
