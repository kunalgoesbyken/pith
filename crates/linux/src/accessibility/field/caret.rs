use atspi::CoordType;
use atspi::proxy::accessible::AccessibleProxy;
use atspi::proxy::proxy_ext::ProxyExt;
use atspi::proxy::text::TextProxy;
use pith_core::Rect;
use pith_shell::{leading_edge, trailing_edge};

use super::Space;

async fn glyph(text: &TextProxy<'_>, offset: i32, space: Space) -> Option<Rect> {
    let (x, y, width, height) = text
        .get_character_extents(offset, space.coords())
        .await
        .ok()?;
    if height <= 0 {
        return None;
    }
    space.locate(Rect {
        x,
        y,
        width,
        height,
    })
}

pub(crate) async fn rect(
    text: &TextProxy<'_>,
    caret: i32,
    count: i32,
    previous_breaks_line: bool,
    space: Space,
) -> Option<Rect> {
    if caret > 0
        && !previous_breaks_line
        && let Some(last) = glyph(text, caret - 1, space).await
    {
        return Some(trailing_edge(last));
    }
    if caret < count {
        return glyph(text, caret, space).await.map(leading_edge);
    }
    None
}

pub(crate) async fn has_selection(text: &TextProxy<'_>) -> bool {
    if text.get_n_selections().await.unwrap_or(0) < 1 {
        return false;
    }
    text.get_selection(0)
        .await
        .is_ok_and(|(start, end)| start != end)
}

pub(crate) async fn element(node: &AccessibleProxy<'_>, space: Space) -> Option<Rect> {
    let component = node.proxies().await.ok()?.component().await.ok()?;
    let extents = component.get_extents(space.coords()).await.ok()?;
    let (x, y, width, height) = extents;
    let local = Rect {
        x,
        y,
        width,
        height,
    };
    let placed = match space {
        Space::Screen => {
            let window = component.get_extents(CoordType::Window).await.ok()?;
            (extents != window).then_some(local)
        }
        Space::Window(_) => space.locate(local),
    };
    placed.filter(|rect| rect.width > 0 && rect.height > 0)
}
