use windows::Win32::Foundation::{POINT, RECT};

use super::grid::{MIN_THUMB, PAGE_OVERLAP, THUMB_INSET, THUMB_WIDTH, THUMB_ZONE};
use crate::ui::{Scale, rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Thumb,
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grip {
    #[default]
    Rest,
    Hot,
    Held {
        grab: i32,
        from: i32,
        extent: i32,
    },
}

impl Grip {
    pub fn is_held(self) -> bool {
        matches!(self, Self::Held { .. })
    }

    pub fn is_hot(self) -> bool {
        self == Self::Hot
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    edge: i32,
    inset: i32,
    width: i32,
    zone: i32,
    length: i32,
    travel: i32,
    room: i32,
    page: i32,
    height: i32,
}

impl Bar {
    pub fn new(scale: Scale, viewport: (i32, i32), content_height: i32) -> Option<Self> {
        let room = content_height - viewport.1;
        if room <= 0 {
            return None;
        }
        let inset = scale.px(THUMB_INSET);
        let track = viewport.1 - 2 * inset;
        let length = (track * viewport.1 / content_height).max(scale.px(MIN_THUMB));
        Some(Self {
            edge: viewport.0,
            inset,
            width: scale.px(THUMB_WIDTH),
            zone: scale.px(THUMB_ZONE),
            length,
            travel: (track - length).max(0),
            room,
            page: (viewport.1 - scale.px(PAGE_OVERLAP)).max(1),
            height: viewport.1,
        })
    }

    pub fn thumb(&self, scroll: i32) -> RECT {
        let top = self.inset + self.travel * scroll.clamp(0, self.room) / self.room;
        rect(
            self.edge - self.inset - self.width,
            top,
            self.width,
            self.length,
        )
    }

    pub fn drag(&self, from: i32, top: i32) -> i32 {
        if self.travel == 0 {
            return from.clamp(0, self.room);
        }
        let start = self.thumb(from).top;
        if top == start {
            return from.clamp(0, self.room);
        }
        if top <= self.inset {
            return 0;
        }
        if top >= self.inset + self.travel {
            return self.room;
        }
        let moved = i64::from(top - start) * i64::from(self.room);
        let half = i64::from(self.travel / 2);
        let step = if moved < 0 {
            moved - half
        } else {
            moved + half
        } / i64::from(self.travel);
        (i64::from(from) + step).clamp(0, i64::from(self.room)) as i32
    }

    pub fn page(&self) -> i32 {
        self.page
    }

    pub fn hit(&self, scroll: i32, point: POINT) -> Option<Hit> {
        let inside = point.x >= self.edge - self.zone
            && point.x < self.edge
            && (0..self.height).contains(&point.y);
        if !inside {
            return None;
        }
        let thumb = self.thumb(scroll);
        Some(if point.y < thumb.top {
            Hit::Above
        } else if point.y >= thumb.bottom {
            Hit::Below
        } else {
            Hit::Thumb
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGICAL_VIEW: (i32, i32) = (880, 600);
    const LOGICAL_CONTENT: i32 = 1500;

    fn bar_at(dpi: u32) -> (Bar, Scale) {
        let scale = Scale(dpi);
        let viewport = (scale.px(LOGICAL_VIEW.0), scale.px(LOGICAL_VIEW.1));
        let bar = Bar::new(scale, viewport, scale.px(LOGICAL_CONTENT)).unwrap();
        (bar, scale)
    }

    fn at(x: i32, y: i32) -> POINT {
        POINT { x, y }
    }

    #[test]
    fn there_is_no_bar_when_the_content_fits_the_view() {
        let scale = Scale(96);
        assert_eq!(Bar::new(scale, LOGICAL_VIEW, 400), None);
        assert_eq!(Bar::new(scale, LOGICAL_VIEW, LOGICAL_VIEW.1), None);
        assert!(Bar::new(scale, LOGICAL_VIEW, LOGICAL_VIEW.1 + 1).is_some());
    }

    #[test]
    fn the_top_and_bottom_edges_map_to_the_first_and_last_offset() {
        let (bar, _) = bar_at(96);
        let room = bar.room;
        assert_eq!(bar.drag(0, bar.inset + bar.travel), room);
        assert_eq!(bar.drag(room, bar.inset), 0);
        assert_eq!(bar.thumb(room).bottom, bar.height - bar.inset);
        assert_eq!(bar.thumb(0).top, bar.inset);
    }

    #[test]
    fn a_pointer_past_either_end_is_clamped_to_the_content_range() {
        let (bar, _) = bar_at(96);
        for from in [0, bar.room / 2, bar.room] {
            assert_eq!(bar.drag(from, -5_000), 0);
            assert_eq!(bar.drag(from, i32::MIN / 2), 0);
            assert_eq!(bar.drag(from, 5_000), bar.room);
            assert_eq!(bar.drag(from, i32::MAX / 2), bar.room);
        }
    }

    #[test]
    fn the_middle_of_the_travel_is_the_middle_of_the_content() {
        let (bar, _) = bar_at(96);
        let middle = bar.inset + bar.travel / 2;
        assert!((bar.drag(0, middle) - bar.room / 2).abs() <= 1);
    }

    #[test]
    fn pressing_and_not_moving_keeps_every_offset_exactly() {
        for dpi in [96, 144, 192] {
            let (bar, _) = bar_at(dpi);
            let edges = [0, 1, 2, bar.room - 2, bar.room - 1, bar.room];
            for from in (0..=bar.room).step_by(3).chain(edges) {
                assert_eq!(
                    bar.drag(from, bar.thumb(from).top),
                    from,
                    "{dpi} dpi, {from}"
                );
            }
        }
    }

    #[test]
    fn moving_down_never_scrolls_up_and_moving_up_never_scrolls_down() {
        let (bar, _) = bar_at(96);
        for from in (0..=bar.room).step_by(11) {
            let start = bar.thumb(from).top;
            let mut last = from;
            for step in 1..=bar.travel {
                let now = bar.drag(from, start + step);
                assert!(now >= last, "{from} down {step}");
                last = now;
            }
            let mut last = from;
            for step in 1..=bar.travel {
                let now = bar.drag(from, start - step);
                assert!(now <= last, "{from} up {step}");
                last = now;
            }
        }
    }

    #[test]
    fn the_same_page_maps_to_the_same_share_of_its_content_at_every_dpi() {
        let (small, _) = bar_at(96);
        let (large, _) = bar_at(144);
        assert_eq!(large.room, small.room * 3 / 2);
        for share in [0, 25, 50, 75, 100] {
            let top_small = small.inset + small.travel * share / 100;
            let top_large = large.inset + large.travel * share / 100;
            let found_small = i64::from(small.drag(0, top_small)) * 100 / i64::from(small.room);
            let found_large = i64::from(large.drag(0, top_large)) * 100 / i64::from(large.room);
            assert!((found_small - found_large).abs() <= 1, "{share}%");
        }
    }

    #[test]
    fn a_window_too_small_for_the_minimum_thumb_cannot_travel() {
        let scale = Scale(96);
        let bar = Bar::new(scale, (880, 40), 4_000).unwrap();
        assert_eq!(bar.travel, 0);
        assert_eq!(bar.drag(0, 1_000), 0);
        assert_eq!(bar.drag(5, 1_000), 5);
        assert_eq!(bar.thumb(bar.room).top, bar.inset);
    }

    #[test]
    fn a_click_is_a_thumb_a_page_up_a_page_down_or_nothing() {
        let (bar, _) = bar_at(96);
        let scroll = bar.room / 2;
        let thumb = bar.thumb(scroll);
        let x = thumb.left + 1;
        assert_eq!(bar.hit(scroll, at(x, thumb.top + 1)), Some(Hit::Thumb));
        assert_eq!(bar.hit(scroll, at(x, thumb.top - 1)), Some(Hit::Above));
        assert_eq!(bar.hit(scroll, at(x, thumb.bottom)), Some(Hit::Below));
        assert_eq!(bar.hit(scroll, at(x, -1)), None);
        assert_eq!(bar.hit(scroll, at(x, bar.height)), None);
        assert_eq!(
            bar.hit(scroll, at(bar.edge - bar.zone - 1, thumb.top + 1)),
            None
        );
        assert_eq!(bar.hit(scroll, at(bar.edge, thumb.top + 1)), None);
    }

    #[test]
    fn a_page_step_is_a_view_minus_the_overlap_and_never_zero() {
        let (bar, scale) = bar_at(96);
        assert_eq!(bar.page(), LOGICAL_VIEW.1 - scale.px(PAGE_OVERLAP));
        let tiny = Bar::new(scale, (880, 10), 400).unwrap();
        assert_eq!(tiny.page(), 1);
    }
}
