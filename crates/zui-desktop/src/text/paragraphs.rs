//! Bounded paragraph shaping reuse and immutable global interaction geometry.
use super::*;
use std::{collections::VecDeque, ops::Range};
use unicode_segmentation::UnicodeSegmentation;
use zui_core::api::text::*;
use zui_render::types::{Point, Rect};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParagraphCacheStats {
    pub shaped: u64,
    pub hits: u64,
    pub entries: usize,
}
#[derive(Default)]
pub(crate) struct ParagraphCache {
    entries: VecDeque<Cached>,
    stats: ParagraphCacheStats,
}
struct Cached {
    text: RichText,
    style: TextStyle,
    width: TextWidth,
    epoch: u64,
    layout: RichTextLayout,
}
#[derive(Clone)]
struct Part {
    start: usize,
    end: usize,
    next: usize,
    y: f64,
    layout: RichTextLayout,
}
struct DocumentGeometry {
    parts: Vec<Part>,
    boundaries: Vec<usize>,
}
impl DocumentGeometry {
    fn locate(&self, p: TextPosition) -> Result<usize, TextGeometryError> {
        if self.boundaries.binary_search(&p.byte_index).is_err() {
            return Err(TextGeometryError::InvalidPosition);
        }
        Ok(self
            .parts
            .partition_point(|part| part.start <= p.byte_index)
            .saturating_sub(1))
    }
    fn local(part: &Part, p: TextPosition) -> TextPosition {
        TextPosition {
            byte_index: p
                .byte_index
                .saturating_sub(part.start)
                .min(part.end - part.start),
            ..p
        }
    }
    fn global(part: &Part, p: TextPosition) -> TextPosition {
        TextPosition {
            byte_index: part.start + p.byte_index,
            ..p
        }
    }
    fn translated(mut rect: Rect, y: f64) -> Rect {
        rect.origin.y += y;
        rect
    }
}
impl TextGeometry for DocumentGeometry {
    fn cursor_at(&self, p: Point) -> Result<TextPosition, TextGeometryError> {
        if !p.is_finite() {
            return Err(TextGeometryError::InvalidPoint);
        }
        let index = self
            .parts
            .partition_point(|part| part.y <= p.y)
            .saturating_sub(1);
        let part = &self.parts[index];
        let local = part
            .layout
            .interactive
            .geometry
            .cursor_at(Point::new(p.x, p.y - part.y))?;
        let global = Self::global(part, local);
        self.locate(global)?;
        Ok(global)
    }
    fn caret(&self, p: TextPosition, width: f32) -> Result<Rect, TextGeometryError> {
        let part = &self.parts[self.locate(p)?];
        Ok(Self::translated(
            part.layout
                .interactive
                .geometry
                .caret(Self::local(part, p), width)?,
            part.y,
        ))
    }
    fn selection_rects(
        &self,
        anchor: TextPosition,
        focus: TextPosition,
    ) -> Result<Vec<Rect>, TextGeometryError> {
        self.locate(anchor)?;
        self.locate(focus)?;
        let (a, b) = if anchor.byte_index <= focus.byte_index {
            (anchor, focus)
        } else {
            (focus, anchor)
        };
        let mut rects = Vec::new();
        for part in &self.parts {
            if b.byte_index < part.start || a.byte_index > part.end {
                continue;
            }
            let local_a = Self::local(part, a);
            let local_b = Self::local(part, b);
            rects.extend(
                part.layout
                    .interactive
                    .geometry
                    .selection_rects(local_a, local_b)?
                    .into_iter()
                    .map(|r| Self::translated(r, part.y)),
            );
            if a.byte_index <= part.end && b.byte_index >= part.next && part.next > part.end {
                rects.push(Self::translated(
                    part.layout.interactive.geometry.caret(
                        TextPosition {
                            byte_index: part.end - part.start,
                            affinity: TextAffinity::Upstream,
                        },
                        2.0,
                    )?,
                    part.y,
                ));
            }
        }
        Ok(rects)
    }
    fn move_visual(
        &self,
        p: TextPosition,
        direction: VisualDirection,
    ) -> Result<TextPosition, TextGeometryError> {
        let index = self.locate(p)?;
        let part = &self.parts[index];
        let local = Self::local(part, p);
        let next = part
            .layout
            .interactive
            .geometry
            .move_visual(local, direction)?;
        if next != local {
            return Ok(Self::global(part, next));
        }
        match direction {
            VisualDirection::Right if index + 1 < self.parts.len() => Ok(TextPosition {
                byte_index: self.parts[index + 1].start,
                affinity: TextAffinity::Downstream,
            }),
            VisualDirection::Left if index > 0 => Ok(TextPosition {
                byte_index: self.parts[index - 1].end,
                affinity: TextAffinity::Upstream,
            }),
            _ => Ok(p),
        }
    }
}
impl ParleyText {
    pub fn paragraph_cache_stats(&self) -> ParagraphCacheStats {
        ParagraphCacheStats {
            entries: self.paragraph_cache.entries.len(),
            ..self.paragraph_cache.stats
        }
    }
    pub fn clear_paragraph_cache(&mut self) {
        self.paragraph_cache.entries.clear();
    }
    fn cached_paragraph(
        &mut self,
        text: RichText,
        style: &TextStyle,
        width: TextWidth,
    ) -> Result<RichTextLayout, TextError> {
        if let Some(index) = self.paragraph_cache.entries.iter().position(|entry| {
            entry.epoch == self.epoch
                && entry.text == text
                && entry.style == *style
                && entry.width == width
        }) {
            let entry = self.paragraph_cache.entries.remove(index).unwrap();
            let layout = entry.layout.clone();
            self.paragraph_cache.entries.push_back(entry);
            self.paragraph_cache.stats.hits += 1;
            return Ok(layout);
        }
        let layout = self.rich_layout(RichTextRequest {
            text: &text,
            style,
            width,
        })?;
        self.paragraph_cache.stats.shaped += 1;
        self.paragraph_cache.entries.push_back(Cached {
            text,
            style: style.clone(),
            width,
            epoch: self.epoch,
            layout: layout.clone(),
        });
        // Bound source and glyph payload as well as entry count. Retained results
        // held by callers are separate ownership, as with ordinary text layouts.
        while self.paragraph_cache.entries.len() > 128
            || self
                .paragraph_cache
                .entries
                .iter()
                .map(|e| e.text.text().len())
                .sum::<usize>()
                > self.limits.max_text_bytes
            || self
                .paragraph_cache
                .entries
                .iter()
                .flat_map(|e| &e.layout.interactive.layout.runs)
                .map(|r| r.glyphs.len())
                .sum::<usize>()
                > self.limits.max_glyphs
        {
            self.paragraph_cache.entries.pop_front();
        }
        Ok(layout)
    }
    pub(crate) fn rich_paragraphs(
        &mut self,
        request: RichTextRequest<'_>,
    ) -> Result<RichTextLayout, TextError> {
        if request.text.text().len() > self.limits.max_text_bytes {
            return Err(TextError::BudgetExceeded);
        }
        let mut parts = Vec::new();
        let mut start = 0;
        let mut y = 0.0;
        for (index, paragraph) in request.text.text().split('\n').enumerate() {
            let next = start
                + paragraph.len()
                + usize::from(start + paragraph.len() < request.text.text().len());
            let length = if next > start + paragraph.len() {
                paragraph.strip_suffix('\r').unwrap_or(paragraph).len()
            } else {
                paragraph.len()
            };
            let end = start + length;
            let text = request.text.slice(start..end)?;
            let layout = self.cached_paragraph(text, request.style, request.width)?;
            let attributes = &request.text.paragraph_styles()[index];
            y += f64::from(attributes.space_before);
            parts.push(Part {
                start,
                end,
                next,
                y,
                layout,
            });
            y += parts.last().unwrap().layout.interactive.layout.size.height
                + f64::from(attributes.space_after);
            start = next;
        }
        self.compose_parts(parts, y, request.text.text())
    }
    fn compose_parts(
        &self,
        parts: Vec<Part>,
        height: f64,
        source: &str,
    ) -> Result<RichTextLayout, TextError> {
        let mut objects = Vec::new();
        let mut runs = Vec::new();
        let mut lines = Vec::new();
        let mut foregrounds = Vec::new();
        let mut backgrounds = Vec::new();
        let mut decorations = Vec::new();
        let mut width = 0.0_f64;
        for part in &parts {
            objects.extend(part.layout.objects.iter().map(|o| {
                let mut o = o.clone();
                o.object.byte_index += part.start;
                o.rect.origin.y += part.y;
                o
            }));
            let layout = &part.layout.interactive.layout;
            width = width.max(layout.size.width);
            for run in &layout.runs {
                let mut run = run.clone();
                for g in &mut run.glyphs {
                    g.y += part.y as f32;
                }
                runs.push(run);
            }
            for line in &layout.lines {
                lines.push(TextLine {
                    text_range: Range {
                        start: line.text_range.start + part.start,
                        end: line.text_range.end + part.start,
                    },
                    baseline: line.baseline + part.y as f32,
                    height: line.height,
                });
            }
            foregrounds.extend_from_slice(&part.layout.foregrounds);
            for (target, items) in [
                (&mut backgrounds, &part.layout.backgrounds),
                (&mut decorations, &part.layout.decorations),
            ] {
                target.extend(items.iter().map(|d| TextDecoration {
                    rect: DocumentGeometry::translated(d.rect, part.y),
                    color: d.color,
                }));
            }
        }
        if runs.iter().map(|r| r.glyphs.len()).sum::<usize>() > self.limits.max_glyphs {
            return Err(TextError::BudgetExceeded);
        }
        let faces: std::collections::BTreeSet<_> = runs.iter().map(|r| r.font.id()).collect();
        if faces.len() > self.limits.max_font_faces {
            return Err(TextError::BudgetExceeded);
        }
        let size = Size::new(width, height);
        if !size.is_valid() || height > f64::from(f32::MAX) {
            return Err(TextError::InvalidStyle);
        }
        let first_baseline = lines.first().map(|l| l.baseline);
        let mut boundaries: Vec<_> = source.grapheme_indices(true).map(|(i, _)| i).collect();
        boundaries.push(source.len());
        Ok(RichTextLayout {
            objects,
            interactive: InteractiveTextLayout {
                layout: TextLayout {
                    size,
                    first_baseline,
                    lines,
                    runs,
                    font_epoch: self.epoch,
                },
                geometry: Arc::new(DocumentGeometry { parts, boundaries }),
            },
            foregrounds,
            backgrounds,
            decorations,
        })
    }
}
