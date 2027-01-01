use super::*;
use zui_render::types::Rect;
#[derive(Clone)]
struct Part {
    index: usize,
    start: usize,
    end: usize,
    next: usize,
    y: f64,
    layout: Arc<RichTextLayout>,
}
struct Geometry {
    parts: Vec<Part>,
    boundaries: Arc<Vec<usize>>,
}
impl Geometry {
    fn validate(&self, p: TextPosition) -> Result<(), TextGeometryError> {
        if self.boundaries.binary_search(&p.byte_index).is_ok() {
            Ok(())
        } else {
            Err(TextGeometryError::InvalidPosition)
        }
    }
    fn part(&self, p: TextPosition) -> Result<&Part, TextGeometryError> {
        self.validate(p)?;
        self.parts
            .iter()
            .find(|part| {
                p.byte_index >= part.start
                    && (p.byte_index < part.next
                        || (part.next == part.end && p.byte_index == part.end))
            })
            .ok_or(TextGeometryError::UnpreparedPosition)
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
}
fn shifted(mut r: Rect, y: f64) -> Rect {
    r.origin.y += y;
    r
}
impl TextGeometry for Geometry {
    fn cursor_at(&self, p: Point) -> Result<TextPosition, TextGeometryError> {
        if !p.is_finite() {
            return Err(TextGeometryError::InvalidPoint);
        }
        let part = self
            .parts
            .iter()
            .min_by(|a, b| {
                let distance = |part: &Part| {
                    let h = part.layout.interactive.layout.size.height;
                    if p.y < part.y {
                        part.y - p.y
                    } else if p.y > part.y + h {
                        p.y - part.y - h
                    } else {
                        0.0
                    }
                };
                distance(a).total_cmp(&distance(b))
            })
            .ok_or(TextGeometryError::UnpreparedPosition)?;
        let local = part
            .layout
            .interactive
            .geometry
            .cursor_at(Point::new(p.x, p.y - part.y))?;
        let global = Self::global(part, local);
        self.validate(global)?;
        Ok(global)
    }
    fn caret(&self, p: TextPosition, width: f32) -> Result<Rect, TextGeometryError> {
        let part = self.part(p)?;
        Ok(shifted(
            part.layout
                .interactive
                .geometry
                .caret(Self::local(part, p), width)?,
            part.y,
        ))
    }
    fn selection_rects(
        &self,
        a: TextPosition,
        b: TextPosition,
    ) -> Result<Vec<Rect>, TextGeometryError> {
        self.validate(a)?;
        self.validate(b)?;
        let (a, b) = if a.byte_index <= b.byte_index {
            (a, b)
        } else {
            (b, a)
        };
        let mut rects = Vec::new();
        for part in &self.parts {
            if a.byte_index > part.end || b.byte_index < part.start {
                continue;
            }
            rects.extend(
                part.layout
                    .interactive
                    .geometry
                    .selection_rects(Self::local(part, a), Self::local(part, b))?
                    .into_iter()
                    .map(|r| shifted(r, part.y)),
            );
            if part.next > part.end && a.byte_index <= part.end && b.byte_index >= part.next {
                let p = TextPosition {
                    byte_index: part.end - part.start,
                    affinity: TextAffinity::Upstream,
                };
                rects.push(shifted(
                    part.layout.interactive.geometry.caret(p, 2.0)?,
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
        let part = self.part(p)?;
        let local = Self::local(part, p);
        let next = part
            .layout
            .interactive
            .geometry
            .move_visual(local, direction)?;
        if next != local {
            return Ok(Self::global(part, next));
        }
        let index = match direction {
            VisualDirection::Left => part.index.checked_sub(1),
            VisualDirection::Right => part.index.checked_add(1),
        };
        if let Some(other) = self.parts.iter().find(|other| Some(other.index) == index) {
            return Ok(TextPosition {
                byte_index: if direction == VisualDirection::Left {
                    other.end
                } else {
                    other.start
                },
                affinity: if direction == VisualDirection::Left {
                    TextAffinity::Upstream
                } else {
                    TextAffinity::Downstream
                },
            });
        }
        Ok(p)
    }
}
pub(super) fn compose(
    paragraphs: &[Paragraph],
    index: &ExtentIndex,
    needed: &BTreeSet<usize>,
    boundaries: Arc<Vec<usize>>,
    epoch: u64,
) -> Result<RichTextLayout, TextError> {
    let mut parts = Vec::new();
    let mut runs = Vec::new();
    let mut lines = Vec::new();
    let mut foregrounds = Vec::new();
    let mut backgrounds = Vec::new();
    let mut decorations = Vec::new();
    let mut objects = Vec::new();
    let mut width = 0.0_f64;
    for i in needed {
        let paragraph = &paragraphs[*i];
        let layout = paragraph
            .layout
            .as_ref()
            .ok_or(TextError::InteractionUnavailable)?;
        let y = index.item(*i).map_err(|_| TextError::InvalidSpan)?.start;
        if y > f64::from(f32::MAX) {
            return Err(TextError::BudgetExceeded);
        }
        width = width.max(layout.interactive.layout.size.width);
        for run in &layout.interactive.layout.runs {
            let mut run = run.clone();
            for glyph in &mut run.glyphs {
                glyph.y += y as f32;
            }
            runs.push(run);
        }
        for line in &layout.interactive.layout.lines {
            let mut line = line.clone();
            line.baseline += y as f32;
            line.text_range.start += paragraph.range.start;
            line.text_range.end += paragraph.range.start;
            lines.push(line);
        }
        foregrounds.extend_from_slice(&layout.foregrounds);
        for (target, source) in [
            (&mut backgrounds, &layout.backgrounds),
            (&mut decorations, &layout.decorations),
        ] {
            target.extend(source.iter().map(|d| TextDecoration {
                rect: shifted(d.rect, y),
                color: d.color,
            }));
        }
        objects.extend(layout.objects.iter().map(|o| {
            let mut o = o.clone();
            o.object.byte_index += paragraph.range.start;
            o.rect = shifted(o.rect, y);
            o
        }));
        parts.push(Part {
            index: *i,
            start: paragraph.range.start,
            end: paragraph.range.end,
            next: paragraphs
                .get(i + 1)
                .map_or(paragraph.range.end, |p| p.range.start),
            y,
            layout: layout.clone(),
        });
    }
    Ok(RichTextLayout {
        interactive: InteractiveTextLayout {
            layout: TextLayout {
                size: Size::new(width, index.total_extent()),
                first_baseline: lines.first().map(|l| l.baseline),
                lines,
                runs,
                font_epoch: epoch,
            },
            geometry: Arc::new(Geometry { parts, boundaries }),
        },
        foregrounds,
        backgrounds,
        decorations,
        objects,
    })
}
