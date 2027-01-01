#[cfg(feature = "gpu")]
use std::sync::Arc;
use zui_render::paint::{Frame, Scene};
#[cfg(feature = "gpu")]
use zui_render::platform::NativeWindow;
use zui_render::platform::PlatformError;
use zui_render::renderer::{Presentation, Presenter};

#[cfg(feature = "cpu")]
pub struct CpuPresenter<S> {
    renderer: crate::RetainedCpuRenderer,
    surface: S,
}

#[cfg(feature = "cpu")]
impl<S: zui_render::platform::PixelPresenter> CpuPresenter<S> {
    pub fn new(surface: S, limits: zui_render::paint::RenderLimits) -> Self {
        Self {
            renderer: crate::RetainedCpuRenderer::new(limits),
            surface,
        }
    }
}

#[cfg(feature = "cpu")]
impl<S: zui_render::platform::PixelPresenter> Presenter for CpuPresenter<S> {
    fn set_glyph_error_policy(&mut self, policy: zui_render::paint::GlyphErrorPolicy) {
        self.renderer.set_glyph_error_policy(policy);
    }
    fn glyph_preparation_stats(&self) -> Option<&zui_render::paint::GlyphPreparationStats> {
        Some(self.renderer.glyph_preparation_stats())
    }
    fn present(&mut self, scene: &Scene, frame: Frame) -> Result<Presentation, PlatformError> {
        let pixels = self.renderer.render(scene, frame)?;
        self.surface.present(pixels)?;
        Ok(Presentation::Presented)
    }
}

#[cfg(feature = "gpu")]
impl Presenter for crate::GpuSurface<Arc<dyn NativeWindow>> {
    fn set_glyph_error_policy(&mut self, policy: zui_render::paint::GlyphErrorPolicy) {
        crate::GpuSurface::set_glyph_error_policy(self, policy);
    }
    fn glyph_preparation_stats(&self) -> Option<&zui_render::paint::GlyphPreparationStats> {
        Some(crate::GpuSurface::glyph_preparation_stats(self))
    }
    fn present(&mut self, scene: &Scene, frame: Frame) -> Result<Presentation, PlatformError> {
        Ok(crate::GpuSurface::present(self, scene, frame)?)
    }
}

#[cfg(feature = "gpu")]
pub struct Gpu;

#[cfg(feature = "gpu")]
impl zui_render::renderer::RendererFactory for Gpu {
    fn create(
        &self,
        window: Arc<dyn NativeWindow>,
        limits: zui_render::paint::RenderLimits,
    ) -> Result<Box<dyn Presenter>, PlatformError> {
        Ok(Box::new(pollster::block_on(crate::GpuSurface::new(
            window, limits,
        ))?))
    }
}
