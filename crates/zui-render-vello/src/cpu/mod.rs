//! Vello CPU adapter for ZUI's portable drawing protocol.
mod images;
mod retained;
use crate::common::{
    Canvas,
    kurbo::{Affine, BezPath, Stroke},
    peniko::Color,
};
pub use retained::RetainedCpuRenderer;
use vello_cpu::{PixmapMut, RenderContext, Resources};
use zui_render::paint::Scene;
use zui_render::renderer::{Frame, OffscreenRenderer, PixelBuffer, RenderError, RenderLimits};

pub struct CpuRenderer {
    context: RenderContext,
    resources: Resources,
    limits: RenderLimits,
    fonts: crate::common::FontCache,
    preparer: crate::common::ScenePreparer,
    images: images::Images,
}

impl Default for CpuRenderer {
    fn default() -> Self {
        Self::new(RenderLimits::default())
    }
}

impl CpuRenderer {
    pub fn set_glyph_error_policy(&mut self, policy: crate::GlyphErrorPolicy) {
        self.preparer.set_glyph_error_policy(policy);
    }
    pub fn glyph_preparation_stats(&self) -> &crate::GlyphPreparationStats {
        self.preparer.stats()
    }

    pub fn new(limits: RenderLimits) -> Self {
        Self {
            context: RenderContext::new(1, 1),
            resources: Resources::new(),
            limits,
            fonts: crate::common::FontCache::default(),
            preparer: crate::common::ScenePreparer::default(),
            images: images::Images::default(),
        }
    }

    /// Reuses a caller-owned pixel buffer; useful for display driver integration.
    pub fn render_into(
        &mut self,
        scene: &Scene,
        frame: Frame,
        target: &mut PixelBuffer,
    ) -> Result<(), RenderError> {
        let prepared = self.prepare(scene, frame)?;
        self.render_full_into(&prepared, frame, target)
    }

    fn render_full_into(
        &mut self,
        prepared: &crate::common::PreparedScene,
        frame: Frame,
        target: &mut PixelBuffer,
    ) -> Result<(), RenderError> {
        self.prepare_resources(prepared.scene(), false);
        self.render_region_into(
            prepared,
            frame,
            crate::common::damage::DamageRect::full(frame),
            target,
            None,
        )
    }

    pub(crate) fn prepare(
        &mut self,
        scene: &Scene,
        frame: Frame,
    ) -> Result<crate::common::PreparedScene, RenderError> {
        crate::common::dimensions(frame, self.limits)?;
        self.preparer.prepare(scene, frame.scale, self.limits)
    }

    fn prepare_resources(&mut self, scene: &Scene, regional: bool) {
        self.fonts.prepare(scene, regional);
        self.images.prepare(scene, regional);
    }

    pub(crate) fn render_region_into(
        &mut self,
        prepared: &crate::common::PreparedScene,
        frame: Frame,
        region: crate::common::damage::DamageRect,
        target: &mut PixelBuffer,
        plan: Option<&crate::common::damage::DamagePlan>,
    ) -> Result<(), RenderError> {
        let scene = prepared.scene();
        if target.extent() != zui_render::types::Extent::new(region.width, region.height) {
            return Err(RenderError::InvalidTarget);
        }
        let (width, height) = (region.width as u16, region.height as u16);
        self.context.reset_and_resize(width, height);
        crate::common::replay_filtered(
            scene,
            frame,
            region,
            &mut self.fonts,
            &mut CpuCanvas(&mut self.context, &mut self.resources, &mut self.images),
            plan,
        )?;
        self.context.flush();
        let pixmap =
            PixmapMut::new(width, height, target.pixels_mut()).ok_or(RenderError::InvalidTarget)?;
        self.context.render(pixmap, &mut self.resources);
        Ok(())
    }
}

impl OffscreenRenderer for CpuRenderer {
    fn render(&mut self, scene: &Scene, frame: Frame) -> Result<PixelBuffer, RenderError> {
        let prepared = self.prepare(scene, frame)?;
        let mut target = PixelBuffer::new(frame.extent, self.limits)?;
        self.render_full_into(&prepared, frame, &mut target)?;
        Ok(target)
    }
}

struct CpuCanvas<'a>(
    &'a mut RenderContext,
    &'a mut Resources,
    &'a mut images::Images,
);
impl Canvas for CpuCanvas<'_> {
    fn image(
        &mut self,
        image: &zui_render::paint::ImageResource,
        sampling: zui_render::paint::ImageSampling,
    ) -> Result<(), RenderError> {
        use crate::common::kurbo::Shape;
        let pixmap = self.2.get(image)?;
        self.0.set_paint(vello_cpu::Image {
            image: vello_cpu::ImageSource::Pixmap(pixmap),
            sampler: crate::common::image_sampler(sampling),
        });
        let e = image.extent();
        self.0.fill_path(
            &crate::common::kurbo::Rect::new(0.0, 0.0, e.width as f64, e.height as f64)
                .to_path(0.1),
        );
        Ok(())
    }
    fn glyphs(
        &mut self,
        run: &zui_render::paint::GlyphRun,
        font: &crate::common::peniko::FontData,
        color: Color,
    ) -> Result<(), RenderError> {
        self.0.set_paint(color);
        self.0
            .glyph_run(self.1, font)
            .font_size(run.font_size)
            .glyph_transform(crate::common::glyph_transform(run))
            .font_embolden(crate::common::font_embolden(run))
            // Grid-fit small text at the renderer’s device scale.
            .hint(true)
            .normalized_coords(crate::common::coords(run))
            .fill_glyphs(crate::common::glyphs(run))
            .map_err(|error| RenderError::Backend(error.to_string()))
    }
    fn transform(&mut self, transform: Affine) {
        self.0.set_transform(transform);
    }
    fn push_layer(
        &mut self,
        blend: vello_common::peniko::BlendMode,
        opacity: f32,
        filter: Option<vello_common::filter_effects::Filter>,
    ) {
        self.0
            .push_layer(None, Some(blend), Some(opacity), None, filter);
    }
    fn pop_layer(&mut self) {
        self.0.pop_layer();
    }
    fn fill(
        &mut self,
        path: &BezPath,
        paint: vello_common::paint::PaintType,
        rule: vello_common::peniko::Fill,
    ) {
        self.0.set_fill_rule(rule);
        self.0.set_paint(paint);
        self.0.fill_path(path);
        self.0.set_fill_rule(vello_common::peniko::Fill::NonZero);
    }
    fn stroke(&mut self, path: &BezPath, color: vello_common::paint::PaintType, stroke: Stroke) {
        self.0.set_stroke(stroke);
        self.0.set_paint(color);
        self.0.stroke_path(path);
    }
    fn push_clip(&mut self, path: &BezPath) {
        self.0.push_clip_path(path);
    }
    fn pop_clip(&mut self) {
        self.0.pop_clip();
    }
}
