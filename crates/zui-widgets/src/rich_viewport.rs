//! Visible-paragraph layout with a stable text/line scroll anchor.
//! Uses only TextService; custom editor surfaces can reuse it independently.
mod geometry;
use crate::{edit::grapheme_boundaries, virtualization::ExtentIndex};
use alloc::{collections::BTreeSet, sync::Arc, vec::Vec};
use core::ops::Range;
use zui_core::api::text::*;
use zui_render::types::{Point, Size};

struct Paragraph {
    range: Range<usize>,
    text: RichText,
    height: f64,
    layout: Option<Arc<RichTextLayout>>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewportStats {
    pub paragraphs: usize,
    pub resident_layouts: usize,
    pub shaped: usize,
}
#[derive(Default)]
pub struct RichViewport {
    source: RichText,
    paragraphs: Vec<Paragraph>,
    index: Option<ExtentIndex>,
    style: Option<TextStyle>,
    width: f64,
    epoch: u64,
    boundaries: Arc<Vec<usize>>,
    last: Option<RichTextLayout>,
    stats: ViewportStats,
}
impl RichViewport {
    pub fn stats(&self) -> ViewportStats {
        self.stats
    }
    fn paragraph_at(&self, byte: usize) -> usize {
        self.paragraphs
            .partition_point(|p| p.range.start <= byte)
            .saturating_sub(1)
    }
    fn split(source: &RichText, estimate: f64) -> Result<Vec<Paragraph>, TextError> {
        let mut result = Vec::new();
        let mut start = 0;
        for (i, part) in source.text().split('\n').enumerate() {
            let next = start + part.len() + 1;
            let part = if next <= source.text().len() {
                part.strip_suffix('\r').unwrap_or(part)
            } else {
                part
            };
            let end = start + part.len();
            let range = start..end;
            let span_start = source.spans().partition_point(|s| s.range.end <= start);
            let spans = source.spans()[span_start..]
                .iter()
                .take_while(|s| s.range.start < end)
                .map(|s| StyleSpan {
                    range: s.range.start.max(start) - start..s.range.end.min(end) - start,
                    style: s.style.clone(),
                })
                .collect();
            let object_start = source.objects().partition_point(|o| o.byte_index < start);
            let objects = source.objects()[object_start..]
                .iter()
                .take_while(|o| o.byte_index < end)
                .map(|o| {
                    let mut o = o.clone();
                    o.byte_index -= start;
                    o
                })
                .collect();
            let text = RichText::new(part, spans)?
                .with_paragraphs(alloc::vec![source.paragraph_styles()[i].clone()])?
                .with_objects(objects)?;
            let attributes = &source.paragraph_styles()[i];
            let height = estimate + f64::from(attributes.space_before + attributes.space_after);
            result.push(Paragraph {
                range,
                text,
                height,
                layout: None,
            });
            start = next;
        }
        Ok(result)
    }
    fn remap(old: &str, new: &str, mut position: TextPosition) -> TextPosition {
        let mut prefix = old
            .bytes()
            .zip(new.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        while !old.is_char_boundary(prefix) || !new.is_char_boundary(prefix) {
            prefix -= 1;
        }
        let mut suffix = old[prefix..]
            .bytes()
            .rev()
            .zip(new[prefix..].bytes().rev())
            .take_while(|(a, b)| a == b)
            .count();
        while !old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix)
        {
            suffix -= 1;
        }
        position = PositionMap {
            preserves_positions: false,
            old: prefix..old.len() - suffix,
            new: prefix..new.len() - suffix,
        }
        .map(position);
        position.byte_index = grapheme_boundaries(new)
            .find(|i| *i >= position.byte_index)
            .unwrap_or(new.len());
        position
    }
    fn sync(
        &mut self,
        source: &RichText,
        style: &TextStyle,
        width: f64,
        epoch: u64,
    ) -> Result<(), TextError> {
        if source != &self.source || self.paragraphs.is_empty() {
            let estimate = f64::from(style.font_size * style.line_height).max(1.0);
            let mut next = Self::split(source, estimate)?;
            let prefix = self
                .paragraphs
                .iter()
                .zip(&next)
                .take_while(|(a, b)| a.text == b.text)
                .count();
            let suffix = self.paragraphs[prefix..]
                .iter()
                .rev()
                .zip(next[prefix..].iter().rev())
                .take_while(|(a, b)| a.text == b.text)
                .count();
            for (old, new) in self.paragraphs[..prefix]
                .iter_mut()
                .zip(&mut next[..prefix])
            {
                new.height = old.height;
                new.layout = old.layout.take();
            }
            let old_len = self.paragraphs.len();
            let new_len = next.len();
            for (old, new) in self.paragraphs[old_len - suffix..]
                .iter_mut()
                .zip(&mut next[new_len - suffix..])
            {
                new.height = old.height;
                new.layout = old.layout.take();
            }
            self.paragraphs = next;
            self.source = source.clone();
            self.boundaries = Arc::new(grapheme_boundaries(source.text()).collect());
            self.index = Some(
                ExtentIndex::variable(
                    &self.paragraphs.iter().map(|p| p.height).collect::<Vec<_>>(),
                    0.0,
                    Default::default(),
                )
                .map_err(|_| TextError::BudgetExceeded)?,
            );
        }
        if self.style.as_ref() != Some(style) || self.width != width || self.epoch != epoch {
            for p in &mut self.paragraphs {
                p.layout = None;
            }
            self.style = Some(style.clone());
            self.width = width;
            self.epoch = epoch;
        }
        Ok(())
    }
    fn realize(&mut self, index: usize, service: &mut dyn TextService) -> Result<(), TextError> {
        if self.paragraphs[index].layout.is_some() {
            return Ok(());
        }
        let layout = service.layout_rich(RichTextRequest {
            text: &self.paragraphs[index].text,
            style: self.style.as_ref().unwrap(),
            width: TextWidth::AtMost(self.width as f32),
        })?;
        let height = layout.interactive.layout.size.height.max(1.0);
        self.index
            .as_mut()
            .unwrap()
            .update(index, height)
            .map_err(|_| TextError::BudgetExceeded)?;
        self.paragraphs[index].height = height;
        self.paragraphs[index].layout = Some(Arc::new(layout));
        self.stats.shaped += 1;
        Ok(())
    }
    fn caret(&self, position: TextPosition) -> Result<zui_render::types::Rect, TextError> {
        let index = self.paragraph_at(position.byte_index);
        let p = &self.paragraphs[index];
        let local = TextPosition {
            byte_index: position
                .byte_index
                .saturating_sub(p.range.start)
                .min(p.text.text().len()),
            ..position
        };
        let mut caret = p
            .layout
            .as_ref()
            .ok_or(TextError::InteractionUnavailable)?
            .interactive
            .geometry
            .caret(local, 1.5)
            .map_err(TextError::Geometry)?;
        caret.origin.y += self
            .index
            .as_ref()
            .unwrap()
            .item(index)
            .map_err(|_| TextError::InvalidSpan)?
            .start;
        Ok(caret)
    }
    /// Materialize visible paragraphs plus the selection endpoints and their
    /// neighbors. Offscreen extents remain estimates until measured. Returns a
    /// viewport snapshot and the corrected scroll offset preserving its text anchor.
    #[allow(clippy::too_many_arguments)] // Explicit snapshot, viewport and selection inputs.
    pub fn prepare(
        &mut self,
        service: &mut dyn TextService,
        source: &RichText,
        style: &TextStyle,
        viewport: Size,
        offset: f64,
        selection: RichSelection,
        reveal: bool,
    ) -> Result<(RichTextLayout, f64), TextError> {
        if !viewport.is_valid() || !offset.is_finite() || viewport.width > f64::from(f32::MAX) {
            return Err(TextError::InvalidWidth);
        }
        let anchor = self.last.as_ref().and_then(|last| {
            let p = last
                .interactive
                .geometry
                .cursor_at(Point::new(0.0, offset + 0.01))
                .ok()?;
            let caret = last.interactive.geometry.caret(p, 0.0).ok()?;
            Some((p, offset - caret.origin.y))
        });
        let anchor = anchor.map(|(p, dy)| {
            (
                if source.text() != self.source.text() {
                    Self::remap(self.source.text(), source.text(), p)
                } else {
                    p
                },
                dy,
            )
        });
        self.sync(source, style, viewport.width, service.font_epoch())?;
        self.stats.shaped = 0;
        let mut needed = BTreeSet::new();
        for position in [selection.anchor, selection.focus] {
            if self.boundaries.binary_search(&position.byte_index).is_err() {
                return Err(TextError::Geometry(TextGeometryError::InvalidPosition));
            }
            let i = self.paragraph_at(position.byte_index);
            for j in i.saturating_sub(1)..=(i + 1).min(self.paragraphs.len() - 1) {
                needed.insert(j);
            }
        }
        if let Some((p, _)) = anchor {
            needed.insert(self.paragraph_at(p.byte_index));
        }
        for i in needed.iter().copied() {
            self.realize(i, service)?;
        }
        let mut offset = offset.max(0.0);
        if let Some((p, dy)) = anchor {
            offset = (self.caret(p)?.origin.y + dy).max(0.0);
        }
        if reveal {
            let caret = self.caret(selection.focus)?;
            if caret.origin.y < offset {
                offset = caret.origin.y.max(0.0);
            }
            if caret.origin.y + caret.size.height > offset + viewport.height {
                offset = (caret.origin.y + caret.size.height - viewport.height).max(0.0);
            }
        }
        // Extent updates can reveal more short paragraphs. Converge by measuring
        // only newly visible entries; each iteration must realize an entry.
        loop {
            let window = self
                .index
                .as_ref()
                .unwrap()
                .window(offset, viewport.height, 1)
                .map_err(|_| TextError::InvalidWidth)?;
            offset = window.offset;
            let pending: Vec<_> = window
                .items
                .clone()
                .filter(|i| self.paragraphs[*i].layout.is_none())
                .collect();
            needed.extend(window.items);
            if pending.is_empty() {
                break;
            }
            let index_anchor = self
                .index
                .as_ref()
                .unwrap()
                .anchor(offset, viewport.height)
                .map_err(|_| TextError::InvalidWidth)?;
            for i in pending {
                self.realize(i, service)?;
            }
            if let Some(a) = index_anchor {
                offset = self
                    .index
                    .as_ref()
                    .unwrap()
                    .offset_for_anchor(a, viewport.height)
                    .map_err(|_| TextError::InvalidWidth)?;
            }
        }
        for (i, p) in self.paragraphs.iter_mut().enumerate() {
            if !needed.contains(&i) {
                p.layout = None;
            }
        }
        self.stats.paragraphs = self.paragraphs.len();
        self.stats.resident_layouts = needed.len();
        let layout = geometry::compose(
            &self.paragraphs,
            self.index.as_ref().unwrap(),
            &needed,
            self.boundaries.clone(),
            service.font_epoch(),
        )?;
        self.last = Some(layout.clone());
        Ok((layout, offset))
    }
}
