use crate::SkiaRenderer;
use skia_safe::{
    ColorType,
    gpu::{self, BackendRenderTarget, DirectContext, SurfaceOrigin},
};
use zui_render::paint::Scene;
use zui_render::renderer::{Frame, PixelBuffer, RenderError};

impl SkiaRenderer {
    pub(super) fn dimensions(
        &self,
        context: &mut DirectContext,
        scene: &Scene,
        frame: Frame,
    ) -> Result<(i32, i32), RenderError> {
        frame.validate(self.limits)?;
        scene.validate_at_scale(self.limits, frame.scale)?;
        if context.is_device_lost() {
            return Err(RenderError::DeviceLost);
        }
        let max = context.max_render_target_size() as u32;
        if frame.extent.width > max || frame.extent.height > max {
            return Err(RenderError::TargetTooLarge);
        }
        Ok((frame.extent.width as i32, frame.extent.height as i32))
    }

    /// Synchronous readback uses the same native context as window presentation.
    pub(super) fn readback(
        &mut self,
        context: &mut DirectContext,
        scene: &Scene,
        frame: Frame,
    ) -> Result<PixelBuffer, RenderError> {
        self.dimensions(context, scene, frame)?;
        let info = crate::info(frame.extent)?;
        let mut surface = gpu::surfaces::render_target(
            context,
            gpu::Budgeted::Yes,
            &info,
            None,
            None,
            None,
            None,
            None,
        )
        .ok_or_else(|| RenderError::backend("Skia GPU allocation failed"))?;
        self.draw(surface.canvas(), scene, frame)?;
        let mut pixels = PixelBuffer::new(frame.extent, self.limits)?;
        let stride = pixels.stride();
        if !surface.read_pixels(&info, pixels.pixels_mut(), stride, (0, 0)) {
            return Err(RenderError::backend("Skia GPU readback failed"));
        }
        Ok(pixels)
    }

    pub(super) fn submit(
        &mut self,
        context: &mut DirectContext,
        target: &BackendRenderTarget,
        origin: SurfaceOrigin,
        color: ColorType,
        scene: &Scene,
        frame: Frame,
    ) -> Result<(), RenderError> {
        let mut surface = gpu::surfaces::wrap_backend_render_target(
            context, target, origin, color, None, None,
        )
        .ok_or_else(|| RenderError::backend("Skia could not wrap the window render target"))?;
        self.draw(surface.canvas(), scene, frame)?;
        context.flush_and_submit().map_err(RenderError::backend)?;
        Ok(())
    }
}
