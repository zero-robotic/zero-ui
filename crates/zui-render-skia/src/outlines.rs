//! Resolve the exact TTC face and normalized variation coordinates from the scene.
use skia_safe::{Canvas, Paint, PathBuilder};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{NormalizedCoord, Size},
    outline::{DrawSettings, OutlinePen},
};
use zui_render::paint::GlyphRun;
use zui_render::renderer::RenderError;

pub(super) fn draw(canvas: &Canvas, run: &GlyphRun, paint: &Paint) -> Result<(), RenderError> {
    let font = FontRef::from_index(run.font.bytes(), run.font.index())
        .map_err(|_| RenderError::InvalidFont)?;
    let outlines = font.outline_glyphs();
    let coords: Vec<_> = run
        .normalized_coords
        .iter()
        .copied()
        .map(NormalizedCoord::from_bits)
        .collect();
    let mut pen = Pen(PathBuilder::new());
    for g in &run.glyphs {
        let glyph = outlines
            .get(GlyphId::new(g.id))
            .ok_or(RenderError::InvalidFont)?;
        let settings = DrawSettings::unhinted(Size::new(run.font_size), coords.as_slice());
        glyph
            .draw(settings, &mut pen)
            .map_err(|_| RenderError::InvalidFont)?;
        canvas.save();
        canvas
            .translate((g.x, g.y))
            .skew((run.synthesis.skew, 0.))
            .scale((1., -1.));
        canvas.draw_path(&pen.0.detach(), paint);
        canvas.restore();
    }
    Ok(())
}

struct Pen(PathBuilder);
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to((x1, y1), (x, y));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to((x1, y1), (x2, y2), (x, y));
    }
    fn close(&mut self) {
        self.0.close();
    }
}
