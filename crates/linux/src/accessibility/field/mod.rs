mod caret;
mod nearby;
mod space;
mod style;
mod window;

use std::hash::{DefaultHasher, Hash, Hasher};

use atspi::proxy::accessible::ObjectRefExt;
use atspi::proxy::proxy_ext::ProxyExt;
use atspi::proxy::text::TextProxy;
use atspi::{AtspiError, ObjectRefOwned, Role, State};
use pith_core::{
    Config, FieldParts, FieldSnapshot, LINE_BREAKS, Rect, Surrounding, has_text_after, is_redacted,
    place,
};
use pith_shell::{Reading, TEAR_RETRIES, around_bounds, without_astral_fillers};
use zbus::Connection;

use super::focus::Focus;

pub(crate) use space::Space;

struct View {
    caret: i32,
    count: i32,
    surrounding: Option<Surrounding>,
}

pub(crate) fn field_id(target: &ObjectRefOwned) -> u64 {
    let mut hasher = DefaultHasher::new();
    target.hash(&mut hasher);
    hasher.finish()
}

async fn position(text: &TextProxy<'_>) -> Result<Option<(i32, i32)>, AtspiError> {
    let count = text.character_count().await?;
    let caret = text.caret_offset().await?;
    Ok((caret >= 0 && count >= 0).then_some((caret.min(count), count)))
}

async fn around_caret(
    text: &TextProxy<'_>,
    caret: i32,
    count: i32,
    lookback: usize,
) -> Result<(Surrounding, i32), AtspiError> {
    let (start, end) = around_bounds(caret, count, lookback);
    let surrounding = Surrounding {
        before: without_astral_fillers(&text.get_text(start, caret).await?),
        after: without_astral_fillers(&text.get_text(caret, end).await?),
    };
    Ok((surrounding, text.caret_offset().await?))
}

async fn title_unless_redacted(
    connection: &Connection,
    target: &ObjectRefOwned,
    redacted: bool,
) -> String {
    if redacted {
        return String::new();
    }
    window::title(connection, target).await.unwrap_or_default()
}

async fn view(
    text: &TextProxy<'_>,
    redacted: bool,
    lookback: usize,
) -> Result<Option<View>, AtspiError> {
    let Some((mut caret, mut count)) = position(text).await? else {
        return Ok(None);
    };
    if redacted {
        return Ok(Some(View {
            caret,
            count,
            surrounding: None,
        }));
    }
    let mut retries = 0;
    loop {
        let (surrounding, settled) = around_caret(text, caret, count, lookback).await?;
        if settled == caret {
            return Ok(Some(View {
                caret,
                count,
                surrounding: Some(surrounding),
            }));
        }
        if retries == TEAR_RETRIES {
            return Ok(None);
        }
        retries += 1;
        let Some(moved) = position(text).await? else {
            return Ok(None);
        };
        (caret, count) = moved;
    }
}

pub(crate) async fn read(
    connection: &Connection,
    focus: &mut Focus,
    config: &Config,
    works: &[Rect],
    space: Space,
    composing: bool,
) -> Result<Reading, AtspiError> {
    let target = focus.target.clone();
    let node = target.as_accessible_proxy(connection).await?;
    let role = node.get_role().await?;
    let state = node.get_state().await?;
    if !state.contains(State::Editable) || role == Role::Terminal {
        return Ok(Reading::Nothing);
    }
    let single_line = state.contains(State::SingleLine);
    let Ok(text) = node.proxies().await?.text().await else {
        return Ok(Reading::Nothing);
    };
    let identity = focus.identity(connection).await?;
    if identity.pid == std::process::id() {
        return Ok(Reading::Nothing);
    }
    let Some(app) = identity.app.clone() else {
        return Ok(Reading::Nothing);
    };
    let is_password = role == Role::PasswordText;
    let redacted = is_redacted(config, Some(&app), is_password);
    let Some(view) = view(&text, redacted, config.lookback_chars()).await? else {
        return Ok(Reading::Nothing);
    };
    let previous_breaks_line = view
        .surrounding
        .as_ref()
        .is_some_and(|text| text.before.ends_with(LINE_BREAKS));
    let rect = caret::rect(&text, view.caret, view.count, previous_breaks_line, space).await;
    let element = caret::element(&node, space).await;
    let anchor = rect.is_none().then_some(element).flatten();
    let window_title = title_unless_redacted(connection, &target, redacted).await;
    let field = field_id(&target);
    let nearby = if redacted || !config.uses_nearby() {
        focus.nearby.clear();
        Vec::new()
    } else {
        let before_empty = view
            .surrounding
            .as_ref()
            .is_none_or(|text| text.before.trim().is_empty());
        let key = (field, window_title.clone());
        nearby::cues(connection, &mut focus.nearby, &target, key, before_empty).await
    };
    let ahead = if view
        .surrounding
        .as_ref()
        .is_some_and(|text| has_text_after(&text.after))
    {
        style::after_color(&text, view.caret).await
    } else {
        None
    };
    let mut snapshot = FieldSnapshot::from_parts(
        config,
        FieldParts {
            field_id: field,
            app: Some(app),
            window_title,
            surrounding: view.surrounding,
            has_selection: caret::has_selection(&text).await,
            is_password,
            composing,
            private_window: false,
            language: None,
            placement: place(rect, anchor, works),
            style: style::read(&text, view.caret).await,
            after_color: ahead,
            nearby,
        },
    );
    snapshot.single_line = single_line;
    Ok(Reading::Field(Box::new(snapshot), element))
}
