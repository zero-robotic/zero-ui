//! Conservative COLR paint-graph bounds, including COLRv0 without clip boxes.
use super::kurbo::{Affine, Rect};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    color::{Brush, ColorGlyph, ColorPainter, CompositeMode, Transform},
    instance::{LocationRef, Size},
    metrics::BoundingBox,
};

pub(super) fn bounds(
    font: &FontRef<'_>,
    glyph: &ColorGlyph<'_>,
    location: LocationRef<'_>,
    size: f32,
) -> Option<BoundingBox> {
    if let Some(bounds) = glyph.bounding_box(location, Size::new(size)) {
        return Some(bounds);
    }
    let upem = font.metrics(Size::unscaled(), location).units_per_em;
    if upem == 0 {
        return None;
    }
    let mut painter = Bounds {
        font,
        location,
        transforms: vec![Affine::scale(f64::from(size) / f64::from(upem))],
        clips: Vec::new(),
        union: None,
        valid: true,
    };
    glyph.paint(location, &mut painter).ok()?;
    if !painter.valid {
        return None;
    }
    let rect = painter.union.unwrap_or(Rect::ZERO);
    Some(BoundingBox {
        x_min: rect.x0 as f32,
        y_min: rect.y0 as f32,
        x_max: rect.x1 as f32,
        y_max: rect.y1 as f32,
    })
}
struct Bounds<'a, 'b> {
    font: &'a FontRef<'a>,
    location: LocationRef<'b>,
    transforms: Vec<Affine>,
    clips: Vec<Rect>,
    union: Option<Rect>,
    valid: bool,
}
impl Bounds<'_, '_> {
    fn transform(&self) -> Affine {
        self.transforms.last().copied().unwrap_or(Affine::IDENTITY)
    }
    fn clip(&mut self, rect: Rect) {
        if !rect.is_finite() {
            self.valid = false;
        }
        let rect = self
            .clips
            .last()
            .map_or(rect, |parent| super::damage::intersect(*parent, rect));
        // Include clip extents even for destructive composite modes. This may
        // overestimate ink, but cannot under-bound a layer's affected pixels.
        self.union = Some(self.union.map_or(rect, |old| old.union(rect)));
        self.clips.push(rect);
    }
}
impl ColorPainter for Bounds<'_, '_> {
    fn push_transform(&mut self, t: Transform) {
        self.transforms.push(
            self.transform()
                * Affine::new([
                    t.xx as f64,
                    t.yx as f64,
                    t.xy as f64,
                    t.yy as f64,
                    t.dx as f64,
                    t.dy as f64,
                ]),
        );
    }
    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        } else {
            self.valid = false;
        }
    }
    fn push_clip_glyph(&mut self, id: GlyphId) {
        let mut pen = skrifa::outline::pen::ControlBoundsPen::default();
        let outlines = self.font.outline_glyphs();
        if let Some(outline) = outlines.get(id) {
            if outline
                .draw(
                    skrifa::outline::DrawSettings::unhinted(Size::unscaled(), self.location),
                    &mut pen,
                )
                .is_err()
            {
                self.valid = false;
            }
        } else {
            self.valid = false;
        }
        let bbox = pen.bounding_box().unwrap_or_default();
        self.push_clip_box(bbox);
    }
    fn push_clip_box(&mut self, bbox: BoundingBox) {
        self.clip(self.transform().transform_rect_bbox(Rect::new(
            bbox.x_min as f64,
            bbox.y_min as f64,
            bbox.x_max as f64,
            bbox.y_max as f64,
        )));
    }
    fn pop_clip(&mut self) {
        if self.clips.pop().is_none() {
            self.valid = false;
        }
    }
    fn fill(&mut self, _: Brush<'_>) {
        if self.clips.is_empty() {
            self.valid = false;
        }
    }
    fn push_layer(&mut self, _: CompositeMode) {}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glyph_and_transformed_clip_bounds_cover_painted_layers() {
        let font = FontRef::new(include_bytes!("../../../../assets/fonts/NotoSansSC.ttf")).unwrap();
        let mut painter = Bounds {
            font: &font,
            location: LocationRef::default(),
            transforms: vec![Affine::IDENTITY],
            clips: Vec::new(),
            union: None,
            valid: true,
        };
        let id = font.charmap().map('A').unwrap();
        painter.push_clip_glyph(id);
        let original = painter.union.unwrap();
        assert!(original.area() > 0.);
        painter.pop_clip();
        painter.push_transform(Transform {
            xx: 1.,
            yx: 0.,
            xy: 0.,
            yy: 1.,
            dx: 2000.,
            dy: 0.,
        });
        painter.push_clip_glyph(id);
        painter.pop_clip();
        painter.pop_transform();
        let combined = painter.union.unwrap();
        assert!(combined.x1 >= original.x1 + 2000.);
        assert!(painter.valid);
    }
}
