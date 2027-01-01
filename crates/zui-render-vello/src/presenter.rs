#[cfg(feature = "gpu")]
use std::sync::Arc;
use zui_render::paint::Scene;
#[cfg(feature = "gpu")]
use zui_render::platform::{NativeWindow, PlatformError};
use zui_render::renderer::{Frame, Presentation, Presenter, RenderError, RenderLimits};

#[cfg(feature = "cpu")]
pub struct CpuPresenter<S> {
    renderer: crate::RetainedCpuRenderer,
    surface: S,
}

#[cfg(feature = "cpu")]
impl<S: zui_render::platform::PixelPresenter> CpuPresenter<S> {
    pub fn new(surface: S, limits: RenderLimits) -> Self {
        let renderer = crate::RetainedCpuRenderer::new(limits);
        Self { renderer, surface }
    }
    pub fn renderer_mut(&mut self) -> &mut crate::RetainedCpuRenderer {
        &mut self.renderer
    }
}

#[cfg(feature = "cpu")]
impl<S: zui_render::platform::PixelPresenter> Presenter for CpuPresenter<S> {
    fn present(&mut self, scene: &Scene, frame: Frame) -> Result<Presentation, RenderError> {
        let pixels = self.renderer.render(scene, frame)?;
        self.surface.present(pixels)?;
        Ok(Presentation::Presented)
    }
}

#[cfg(feature = "gpu")]
impl Presenter for crate::GpuSurface<Arc<dyn NativeWindow>> {
    fn present(&mut self, scene: &Scene, frame: Frame) -> Result<Presentation, RenderError> {
        crate::GpuSurface::present(self, scene, frame)
    }
}

#[cfg(feature = "gpu")]
pub struct Gpu;

#[cfg(feature = "gpu")]
impl zui_render::renderer::RendererFactory for Gpu {
    fn create(
        &self,
        window: Arc<dyn NativeWindow>,
        limits: RenderLimits,
    ) -> Result<Box<dyn Presenter>, PlatformError> {
        let surface = pollster::block_on(crate::GpuSurface::new(window, limits))?;
        Ok(Box::new(surface))
    }
}
