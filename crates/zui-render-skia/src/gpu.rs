use crate::SkiaRenderer;
use skia_safe::{
    ColorType,
    gpu::{self, BackendRenderTarget, DirectContext, SurfaceOrigin},
};
use zui_render::paint::{Frame, RenderError, Scene};
use zui_render::platform::PlatformError;

pub(super) fn backend(error: impl std::fmt::Display) -> PlatformError {
    PlatformError::Backend(error.to_string())
}

impl SkiaRenderer {
    pub(super) fn dimensions(
        &self,
        context: &DirectContext,
        scene: &Scene,
        frame: Frame,
    ) -> Result<(i32, i32), RenderError> {
        frame.validate(self.limits)?;
        scene.validate(self.limits)?;
        let max = context.max_render_target_size() as u32;
        if frame.extent.width > max || frame.extent.height > max {
            return Err(RenderError::TargetTooLarge);
        }
        Ok((frame.extent.width as i32, frame.extent.height as i32))
    }

    pub(super) fn submit(
        &mut self,
        context: &mut DirectContext,
        target: &BackendRenderTarget,
        origin: SurfaceOrigin,
        color: ColorType,
        scene: &Scene,
        frame: Frame,
    ) -> Result<(), PlatformError> {
        let mut surface =
            gpu::surfaces::wrap_backend_render_target(context, target, origin, color, None, None)
                .ok_or_else(|| backend("Skia could not wrap the window render target"))?;
        self.draw(surface.canvas(), scene, frame)?;
        context.flush_and_submit().map_err(backend)?;
        Ok(())
    }
}
