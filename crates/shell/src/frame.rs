use pith_core::Rect;

pub trait Frames {
    fn focused(&self) -> Option<Rect>;
}

pub fn on_screen(local: Rect, window: Rect) -> Option<Rect> {
    let inside =
        local.x >= 0 && local.y >= 0 && local.x <= window.width && local.y <= window.height;
    inside.then_some(Rect {
        x: local.x.saturating_add(window.x),
        y: local.y.saturating_add(window.y),
        ..local
    })
}
