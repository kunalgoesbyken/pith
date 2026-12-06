use windows::Win32::Foundation::RECT;

use super::grid::{
    BANNER_HEIGHT, CAPTION_MAX, CARET_WIDTH, CONTROL_GAP, FIELD_GAP, FIELD_PAD, HEADING_GAP,
    ITEM_GAP, KEYS_PAD, METER_BAR_GAP, METER_BAR_TALLEST, METER_BAR_WIDTH, METER_GAP,
    METER_LABEL_GAP, METER_TOP, METER_WORD_GAP, MIN_TEXT_WIDTH, NOTE_GAP, PLOT_HEIGHT, ROW_MIN,
    ROW_MIN_CAPTION, ROW_PAD_Y, SAMPLE_HEIGHT, SAMPLE_PAD, SECTION_GAP, STAT_HEIGHT, STAT_PAD_X,
    STAT_PAD_Y, STRIP_GAP, TITLE_GAP, VALUE_WIDTH,
};
use super::item::{Face, Field, Item};
use super::row::{KeyGroup, Meter, PlacedMeter, PlacedRow, PlacedSample, Row, Sample, Voice};
use super::{Block, Placed};
use crate::ui::{
    BUTTON_HEIGHT, FOCUS_MARGIN, KEYCAP_HEIGHT, QUIET_PAD, Rgb, Role, SLIDER_WIDTH, STROKE, Scale,
    TOGGLE_HEIGHT, Text, button_width, chip_width, height, key_columns_height, key_labels,
    keycaps_width, measure, rect, segment_width, toggle_width, width,
};

pub const SEPARATOR: &str = "or";

pub struct Sheet {
    scale: Scale,
    backdrop: Rgb,
    left: i32,
    span: i32,
    y: i32,
    lead: i32,
    next_id: i32,
    blocks: Vec<Block>,
    controls: Vec<Placed>,
}

pub struct Built {
    pub blocks: Vec<Block>,
    pub controls: Vec<Placed>,
    pub bottom: i32,
}

pub struct Start {
    pub top: i32,
    pub first_id: i32,
}

struct RowMetrics {
    sizes: Vec<(i32, i32)>,
    gap: i32,
    all_chips: bool,
    right_width: i32,
    trailing: i32,
    text_span: i32,
    title_line: i32,
    caption_height: i32,
    meter_line: i32,
    text_height: i32,
    height: i32,
}

struct ItemRun {
    sizes: Vec<(i32, i32)>,
    gap: i32,
    all_chips: bool,
    width: i32,
    trailing: i32,
}

struct RowText {
    title: Option<(RECT, String)>,
    caption: Option<(RECT, String, Voice)>,
    meters: Vec<PlacedMeter>,
}

struct RowControls {
    keys: Vec<KeyGroup>,
    separators: Vec<RECT>,
    value: Option<(RECT, String)>,
    status: Option<(RECT, String)>,
}

fn wrapped_height(scale: Scale, text: &str, span: i32, role: Role) -> i32 {
    let style = Text::new(role, Rgb::BLACK).wrapping();
    measure(scale, text, style, span).1
}

fn text_width(scale: Scale, role: Role, text: &str) -> i32 {
    measure(scale, text, Text::new(role, Rgb::BLACK), 0).0
}

fn has_margin(item: &Item) -> bool {
    !matches!(item.face, Face::Segment(_))
}

impl Sheet {
    pub fn new(scale: Scale, backdrop: Rgb, column: (i32, i32), start: Start) -> Self {
        Self {
            scale,
            backdrop,
            left: column.0,
            span: column.1,
            y: start.top,
            lead: 0,
            next_id: start.first_id,
            blocks: Vec::new(),
            controls: Vec::new(),
        }
    }

    pub fn finish(self) -> Built {
        Built {
            blocks: self.blocks,
            controls: self.controls,
            bottom: self.y,
        }
    }

    fn px(&self, logical: i32) -> i32 {
        self.scale.px(logical)
    }

    fn open(&mut self) {
        self.y += self.lead;
        self.lead = self.px(SECTION_GAP);
    }

    fn line(&mut self, role: Role) -> RECT {
        let bounds = rect(self.left, self.y, self.span, self.px(role.line()));
        self.y = bounds.bottom;
        bounds
    }

    pub fn title(&mut self, text: &str) {
        let bounds = self.line(Role::Title);
        self.blocks.push(Block::Title(bounds, text.to_string()));
        self.lead = self.px(TITLE_GAP);
    }

    pub fn banner(&mut self, text: &str, detail: &str, switch: Item) {
        let top = self.y;
        let (switch_width, switch_height) = self.item_size(&switch, 0);
        let text_span = self.span - switch_width + self.px(FOCUS_MARGIN) - self.px(CONTROL_GAP);
        self.title(text);
        let bounds = rect(
            self.left,
            self.y,
            text_span,
            wrapped_height(self.scale, detail, text_span, Role::Body),
        );
        self.y = bounds.bottom;
        self.blocks.push(Block::Lead(bounds, detail.to_string()));
        let block_height = (self.y - top).max(self.px(BANNER_HEIGHT));
        let block = rect(self.left, top, self.span, block_height);
        let right = block.right + self.px(FOCUS_MARGIN);
        let at = rect(
            right - switch_width,
            block.top + (height(block) - switch_height) / 2,
            switch_width,
            switch_height,
        );
        self.place(switch, at);
        self.lead = self.px(TITLE_GAP);
    }

    pub fn heading(&mut self, text: &str) {
        self.open();
        let bounds = self.line(Role::BodyStrong);
        self.y += self.px(HEADING_GAP);
        self.blocks.push(Block::Heading(bounds, text.to_string()));
        self.lead = 0;
    }

    pub fn heading_action(&mut self, text: &str, action: Item) {
        self.open();
        let (action_width, action_height) = self.item_size(&action, 0);
        let bounds = rect(self.left, self.y, self.span, action_height);
        self.y = bounds.bottom;
        self.blocks.push(Block::Heading(bounds, text.to_string()));
        let at = rect(
            bounds.right + self.px(FOCUS_MARGIN) + self.px(QUIET_PAD) - action_width,
            bounds.top,
            action_width,
            action_height,
        );
        self.place(action, at);
        self.lead = 0;
    }

    pub fn note(&mut self, text: &str, voice: Voice) {
        self.y += self.px(NOTE_GAP);
        let bounds = rect(
            self.left,
            self.y,
            self.span,
            wrapped_height(self.scale, text, self.span, Role::Caption),
        );
        self.y = bounds.bottom;
        self.lead = self.px(SECTION_GAP);
        self.blocks
            .push(Block::Note(bounds, text.to_string(), voice));
    }

    pub fn field(&mut self, (field, name): (Field, &str), text: &str, rows: i32) {
        self.lead = 0;
        self.open();
        let pad = self.px(FIELD_PAD);
        let inner = rows * self.px(Role::Body.line());
        let card = rect(self.left, self.y, self.span, inner + 2 * pad);
        self.y = card.bottom;
        self.blocks.push(Block::Card(card));
        self.controls.push(Placed {
            id: field.id(),
            bounds: rect(
                card.left + pad,
                card.top + pad,
                width(card) - 2 * pad,
                inner,
            ),
            item: Item::field(name, field, text),
            backdrop: self.backdrop,
        });
        self.lead = self.px(FIELD_GAP);
    }

    pub fn lead_text(&mut self, text: &str) {
        self.open();
        let bounds = rect(
            self.left,
            self.y,
            self.span,
            wrapped_height(self.scale, text, self.span, Role::Body),
        );
        self.y = bounds.bottom;
        self.blocks.push(Block::Lead(bounds, text.to_string()));
    }

    fn rule(&mut self) {
        let bounds = rect(self.left, self.y, self.span, self.px(STROKE));
        self.y = bounds.bottom;
        self.blocks.push(Block::Rule(bounds));
    }

    fn place(&mut self, item: Item, bounds: RECT) {
        self.next_id += 1;
        self.controls.push(Placed {
            id: self.next_id,
            bounds,
            item,
            backdrop: self.backdrop,
        });
    }

    fn item_size(&self, item: &Item, segment: i32) -> (i32, i32) {
        let scale = self.scale;
        let margins = 2 * self.px(FOCUS_MARGIN);
        match &item.face {
            Face::Toggle => (
                toggle_width(scale) + margins,
                self.px(TOGGLE_HEIGHT) + margins,
            ),
            Face::Segment(_) => (segment, self.px(BUTTON_HEIGHT)),
            Face::Button(tone) => (
                button_width(scale, &item.label, *tone) + margins,
                self.px(BUTTON_HEIGHT) + margins,
            ),
            Face::Chip(_) => (
                chip_width(scale, &item.label) + margins,
                self.px(BUTTON_HEIGHT) + margins,
            ),
            Face::Slider { .. } => (self.px(SLIDER_WIDTH) + margins, self.px(BUTTON_HEIGHT)),
            Face::Nav { .. } | Face::Tile(_) | Face::Strip(_) | Face::Field { .. } => (0, 0),
        }
    }

    fn separator_width(&self) -> i32 {
        text_width(self.scale, Role::Caption, SEPARATOR) + 2 * self.px(ITEM_GAP)
    }

    fn keys_width(&self, chords: &[String]) -> i32 {
        let caps: i32 = chords
            .iter()
            .map(|chord| keycaps_width(self.scale, key_labels(chord)))
            .sum();
        caps + self.separator_width() * chords.len().saturating_sub(1) as i32
    }

    pub fn list(&mut self, rows: Vec<Row>) {
        self.open();
        let placed: Vec<PlacedRow> = rows.into_iter().map(|row| self.row(row)).collect();
        self.blocks.push(Block::List(placed));
    }

    fn row(&mut self, mut row: Row) -> PlacedRow {
        let first_id = self.next_id;
        let slots = row
            .reserve
            .as_ref()
            .map_or(0, |reserve| reserve.items.len());
        let metrics = self.measure_row(&row);
        let bounds = rect(self.left, self.y, self.span, metrics.height);
        self.y = bounds.bottom;
        let text = self.place_text(&row, bounds, &metrics);
        let sample = row
            .sample
            .take()
            .map(|sample| self.place_sample(sample, bounds));
        let controls = self.place_controls(row, bounds, &metrics);
        self.next_id = self.next_id.max(first_id + slots as i32);
        PlacedRow {
            divider: rect(bounds.left, bounds.top, width(bounds), self.px(STROKE)),
            title: text.title,
            caption: text.caption,
            keys: controls.keys,
            separators: controls.separators,
            value: controls.value,
            status: controls.status,
            sample,
            meters: text.meters,
        }
    }

    fn run_of(&self, items: &[Item], joined: bool) -> ItemRun {
        let segment = segment_width(self.scale, items.iter().map(|item| item.label.as_str()));
        let sizes: Vec<(i32, i32)> = items
            .iter()
            .map(|item| self.item_size(item, segment))
            .collect();
        let all_chips =
            items.len() > 1 && items.iter().all(|item| matches!(item.face, Face::Chip(_)));
        let margins = items
            .first()
            .filter(|item| has_margin(item))
            .map_or(0, |_| 2 * self.px(FOCUS_MARGIN));
        let visual_gap = match (joined, all_chips) {
            (true, _) => 0,
            (false, true) => self.separator_width(),
            (false, false) => self.px(ITEM_GAP),
        };
        let gap = (visual_gap - margins).max(0);
        let width = sizes.iter().map(|size| size.0).sum::<i32>()
            + gap * sizes.len().saturating_sub(1) as i32;
        let trailing = items
            .last()
            .filter(|item| has_margin(item))
            .map_or(0, |_| self.px(FOCUS_MARGIN));
        ItemRun {
            sizes,
            gap,
            all_chips,
            width,
            trailing,
        }
    }

    fn text_span_for(&self, right_width: i32, trailing: i32) -> i32 {
        let reserved = if right_width > 0 {
            right_width - trailing + self.px(CONTROL_GAP)
        } else {
            0
        };
        (self.span - reserved).max(self.px(MIN_TEXT_WIDTH))
    }

    fn measure_row(&self, row: &Row) -> RowMetrics {
        let run = self.run_of(&row.items, row.joined);
        let value_width = row
            .value
            .as_ref()
            .map_or(0, |_| self.px(VALUE_WIDTH) + self.px(ITEM_GAP));
        let status_width = row
            .status
            .as_ref()
            .map_or(0, |text| text_width(self.scale, Role::Caption, text));
        let right_width = run.width + value_width + status_width + self.keys_width(&row.keys);
        let trailing = match (row.value.is_some(), row.items.last()) {
            (false, Some(item)) if has_margin(item) => self.px(FOCUS_MARGIN),
            _ => 0,
        };
        let held = row
            .reserve
            .as_ref()
            .map(|reserve| self.run_of(&reserve.items, false));
        let text_span = held
            .iter()
            .fold(self.text_span_for(right_width, trailing), |span, held| {
                span.min(self.text_span_for(held.width, held.trailing))
            });
        let caption_span = text_span.min(self.px(CAPTION_MAX));
        let caption_height = row
            .caption
            .iter()
            .map(|(text, _)| text.as_str())
            .chain(row.reserve.iter().map(|reserve| reserve.caption.as_str()))
            .map(|text| wrapped_height(self.scale, text, caption_span, Role::Caption))
            .max()
            .unwrap_or(0);
        let title_line = if row.title.is_empty() {
            0
        } else {
            self.px(Role::Body.line())
        };
        let minimum = match (&row.sample, &row.caption) {
            (Some(_), _) => self.px(SAMPLE_HEIGHT),
            (None, Some(_)) => self.px(ROW_MIN_CAPTION),
            (None, None) => self.px(ROW_MIN),
        };
        let meter_line = if row.meters.is_empty() {
            0
        } else {
            self.px(METER_TOP) + self.px(Role::Caption.line())
        };
        let text_height = title_line + caption_height + meter_line;
        RowMetrics {
            sizes: run.sizes,
            gap: run.gap,
            all_chips: run.all_chips,
            right_width,
            trailing,
            text_span,
            title_line,
            caption_height,
            meter_line,
            text_height,
            height: (text_height + 2 * self.px(ROW_PAD_Y)).max(minimum),
        }
    }

    fn place_text(&self, row: &Row, bounds: RECT, metrics: &RowMetrics) -> RowText {
        let text_top = bounds.top + (metrics.height - metrics.text_height) / 2;
        let title_line = metrics.title_line;
        let title = (title_line > 0).then(|| {
            let area = rect(bounds.left, text_top, metrics.text_span, title_line);
            (area, row.title.clone())
        });
        let caption = row.caption.as_ref().map(|(text, voice)| {
            let area = rect(
                bounds.left,
                text_top + title_line + metrics.meter_line,
                metrics.text_span.min(self.px(CAPTION_MAX)),
                metrics.caption_height,
            );
            (area, text.clone(), *voice)
        });
        let line = self.px(Role::Caption.line());
        let meters_top = text_top + title_line + metrics.meter_line - line;
        let meters = self.place_meters(&row.meters, (bounds.left, meters_top));
        RowText {
            title,
            caption,
            meters,
        }
    }

    fn place_meters(&self, meters: &[Meter], (mut x, top): (i32, i32)) -> Vec<PlacedMeter> {
        let tallest = METER_BAR_TALLEST;
        let (width, gap) = (self.px(METER_BAR_WIDTH), self.px(METER_BAR_GAP).max(1));
        meters
            .iter()
            .map(|meter| {
                let column = x + self.meter_width(meter) + self.px(METER_GAP);
                let label = self.caption_at(&mut x, top, &meter.label);
                x += self.px(METER_LABEL_GAP);
                let steps = meter.steps();
                let bars = (0..steps)
                    .map(|step| {
                        let height = self.px(tallest * (step as i32 + 2) / (steps as i32 + 1));
                        let area = rect(x, top + self.px(tallest) - height, width, height);
                        x += width + gap;
                        (area, step < usize::from(meter.level))
                    })
                    .collect();
                x += self.px(METER_WORD_GAP) - gap;
                let word = self.caption_at(&mut x, top, meter.word());
                x = column;
                PlacedMeter { label, bars, word }
            })
            .collect()
    }

    fn meter_width(&self, meter: &Meter) -> i32 {
        let caption = |text: &str| text_width(self.scale, Role::Caption, text);
        let bar = self.px(METER_BAR_WIDTH) + self.px(METER_BAR_GAP).max(1);
        let widest = meter
            .words
            .iter()
            .map(|word| caption(word))
            .max()
            .unwrap_or(0);
        caption(&meter.label)
            + self.px(METER_LABEL_GAP)
            + bar * meter.steps() as i32
            + self.px(METER_WORD_GAP)
            - self.px(METER_BAR_GAP).max(1)
            + widest
    }

    fn caption_at(&self, x: &mut i32, top: i32, text: &str) -> (RECT, String) {
        let width = text_width(self.scale, Role::Caption, text);
        let area = rect(*x, top, width, self.px(Role::Caption.line()));
        *x += width;
        (area, text.to_string())
    }

    fn place_sample(&self, sample: Sample, bounds: RECT) -> PlacedSample {
        let line = self.px(Role::Body.line());
        let typed = text_width(self.scale, Role::Body, &sample.typed);
        let pad = self.px(SAMPLE_PAD);
        let card = rect(
            bounds.left,
            bounds.top + (height(bounds) - line - 2 * pad) / 2,
            width(bounds),
            line + 2 * pad,
        );
        let area = rect(card.left + pad, card.top + pad, width(card) - 2 * pad, line);
        let caret = rect(area.left + typed, area.top, self.px(CARET_WIDTH), line);
        PlacedSample {
            card,
            area,
            caret,
            sample,
        }
    }

    fn place_controls(&mut self, row: Row, bounds: RECT, metrics: &RowMetrics) -> RowControls {
        let row_height = height(bounds);
        let mut x = bounds.right + metrics.trailing - metrics.right_width;
        let (keys, mut separators) = self.place_keys(&row.keys, &mut x, bounds);
        let line = self.px(Role::Caption.line());
        let gap = metrics.gap;
        let count = metrics.sizes.len();
        for (index, (item, size)) in row.items.into_iter().zip(&metrics.sizes).enumerate() {
            let top = bounds.top + (row_height - size.1) / 2;
            self.place(item, rect(x, top, size.0, size.1));
            x += size.0;
            if metrics.all_chips && index + 1 < count {
                let line_top = bounds.top + (row_height - line) / 2;
                separators.push(rect(x, line_top, gap, line));
            }
            x += gap;
        }
        let value = row.value.map(|text| {
            let top = bounds.top + (row_height - line) / 2;
            let area = rect(x + self.px(ITEM_GAP) - gap, top, self.px(VALUE_WIDTH), line);
            (area, text)
        });
        let status = row.status.map(|text| {
            let area = rect(
                x,
                bounds.top + (row_height - line) / 2,
                text_width(self.scale, Role::Caption, &text),
                line,
            );
            (area, text)
        });
        RowControls {
            keys,
            separators,
            value,
            status,
        }
    }

    fn place_keys(&self, chords: &[String], x: &mut i32, row: RECT) -> (Vec<KeyGroup>, Vec<RECT>) {
        let row_height = height(row);
        let cap_top = row.top + (row_height - self.px(KEYCAP_HEIGHT)) / 2;
        let line = self.px(Role::Caption.line());
        let mut groups = Vec::new();
        let mut separators = Vec::new();
        for (index, chord) in chords.iter().enumerate() {
            if index > 0 {
                let span = self.separator_width();
                separators.push(rect(*x, row.top + (row_height - line) / 2, span, line));
                *x += span;
            }
            groups.push(KeyGroup {
                origin: (*x, cap_top),
                chord: chord.clone(),
            });
            *x += keycaps_width(self.scale, key_labels(chord));
        }
        (groups, separators)
    }

    pub fn stats(&mut self, tiles: Vec<Item>) {
        self.open();
        self.rule();
        self.y += self.px(STAT_PAD_Y);
        let count = tiles.len().max(1) as i32;
        let each = self.span / count;
        let pad = self.px(STAT_PAD_X);
        let tile_height = self.px(STAT_HEIGHT);
        for (index, tile) in tiles.into_iter().enumerate() {
            let column = self.left + index as i32 * each;
            let inner = if index == 0 { 0 } else { pad };
            if index > 0 {
                let divider = rect(column, self.y, self.px(STROKE), tile_height);
                self.blocks.push(Block::Rule(divider));
            }
            let at = rect(column + inner, self.y, each - inner - pad, tile_height);
            self.place(tile, at);
        }
        self.y += tile_height + self.px(STAT_PAD_Y);
        self.rule();
    }

    pub fn strip(&mut self, strip: Item) {
        self.open();
        let line = self.px(Role::Caption.line());
        let gap = self.px(STRIP_GAP);
        let total = 2 * line + 2 * gap + self.px(PLOT_HEIGHT);
        let bounds = rect(self.left, self.y, self.span, total);
        self.place(strip, bounds);
        self.y = bounds.bottom;
    }

    pub fn keys(&mut self, columns: Vec<(Vec<String>, String)>) {
        self.rule();
        self.y += self.px(KEYS_PAD);
        let bounds = rect(self.left, self.y, self.span, key_columns_height(self.scale));
        self.y = bounds.bottom;
        self.lead = self.px(SECTION_GAP);
        self.blocks.push(Block::Keys(bounds, columns));
    }
}
