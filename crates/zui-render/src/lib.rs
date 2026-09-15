//! Application-facing renderer facade and startup-time backend selection.
//!
//! Backend implementation crates are private dependencies of this facade.
//! Application code sees one lifecycle and one error surface regardless of
//! which backend is selected at build time.

use std::collections::HashMap;

use zui_core::{Color, WindowId};
use zui_platform::{SurfaceTarget, SurfaceTargetKind};
pub use zui_render_api::*;
#[cfg(feature = "wgpu")]
use zui_render_wgpu::WgpuRenderer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RendererKind {
    Wgpu,
    Headless,
}

/// Renderer lifecycle required by `zui-app` for one platform host type.
/// Native GPU renderers attach to a window surface; deterministic/headless
/// renderers can attach an in-memory target while preserving the same calls.
pub trait ApplicationRenderer {
    fn register_image(&mut self, id: ImageId, image: ImageResource);
    fn attach_surface(
        &mut self,
        window: WindowId,
        target: SurfaceTarget,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError>;
    fn resize(&mut self, window: WindowId, metrics: SurfaceMetrics) -> Result<(), RenderError>;
    fn recover_surface(
        &mut self,
        window: WindowId,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError>;
    fn detach_surface(&mut self, window: WindowId);
    fn surface_phase(&self, window: WindowId) -> SurfacePhase;
    fn render_scene(
        &mut self,
        window: WindowId,
        node: &RenderNode,
        clear: Color,
        index: &RenderNodeIndex,
        update: &SceneUpdate,
    ) -> Result<FrameOutcome, RenderError>;
}

/// One deterministic frame submitted through the same application renderer
/// contract as a native GPU frame. It retains the exact scene revision used by
/// the renderer, making end-to-end headless tests inspectable without a window.
#[derive(Clone)]
pub struct HeadlessFrame {
    pub window: WindowId,
    pub metrics: SurfaceMetrics,
    pub clear: Color,
    pub node: RenderNode,
    pub index: RenderNodeIndex,
    pub update: SceneUpdate,
}

#[derive(Default)]
pub struct HeadlessRenderer {
    surfaces: HashMap<WindowId, HeadlessSurface>,
    images: HashMap<ImageId, ImageResource>,
    frames: Vec<HeadlessFrame>,
}

struct HeadlessSurface {
    _target: SurfaceTarget,
    metrics: SurfaceMetrics,
    lifecycle: SurfaceLifecycle,
}

impl HeadlessRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn frames(&self) -> &[HeadlessFrame] {
        &self.frames
    }

    pub fn last_frame(&self) -> Option<&HeadlessFrame> {
        self.frames.last()
    }

    pub fn image_count(&self) -> usize {
        self.images.len()
    }

    pub fn kind(&self) -> RendererKind {
        RendererKind::Headless
    }
}

impl ApplicationRenderer for HeadlessRenderer {
    fn register_image(&mut self, id: ImageId, image: ImageResource) {
        self.images.insert(id, image);
    }

    fn attach_surface(
        &mut self,
        window: WindowId,
        target: SurfaceTarget,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError> {
        if target.kind() != SurfaceTargetKind::Headless {
            return Err(RenderError::UnsupportedSurfaceTarget);
        }
        if self.surfaces.contains_key(&window) {
            return Err(RenderError::SurfaceAlreadyAttached(window));
        }
        let mut lifecycle = SurfaceLifecycle::default();
        lifecycle.transition(SurfacePhase::Attached)?;
        self.surfaces.insert(
            window,
            HeadlessSurface {
                _target: target,
                metrics,
                lifecycle,
            },
        );
        Ok(())
    }

    fn resize(&mut self, window: WindowId, metrics: SurfaceMetrics) -> Result<(), RenderError> {
        let surface = self
            .surfaces
            .get_mut(&window)
            .ok_or(RenderError::SurfaceNotAttached(window))?;
        surface.metrics = metrics;
        surface.lifecycle.transition(SurfacePhase::Resized)?;
        Ok(())
    }

    fn recover_surface(
        &mut self,
        window: WindowId,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError> {
        let surface = self
            .surfaces
            .get_mut(&window)
            .ok_or(RenderError::SurfaceNotAttached(window))?;
        surface.metrics = metrics;
        surface.lifecycle.transition(SurfacePhase::Recovered)?;
        Ok(())
    }

    fn detach_surface(&mut self, window: WindowId) {
        if let Some(mut surface) = self.surfaces.remove(&window) {
            let _ = surface.lifecycle.transition(SurfacePhase::Detached);
        }
    }

    fn surface_phase(&self, window: WindowId) -> SurfacePhase {
        self.surfaces
            .get(&window)
            .map(|surface| surface.lifecycle.phase())
            .unwrap_or(SurfacePhase::Detached)
    }

    fn render_scene(
        &mut self,
        window: WindowId,
        node: &RenderNode,
        clear: Color,
        index: &RenderNodeIndex,
        update: &SceneUpdate,
    ) -> Result<FrameOutcome, RenderError> {
        let surface = self
            .surfaces
            .get_mut(&window)
            .ok_or(RenderError::SurfaceNotAttached(window))?;
        if surface.metrics.physical_size.width == 0 || surface.metrics.physical_size.height == 0 {
            surface
                .lifecycle
                .transition(SurfacePhase::Deferred(FrameDeferReason::Occluded))?;
            return Ok(FrameOutcome::Deferred(FrameDeferReason::Occluded));
        }
        surface.lifecycle.transition(SurfacePhase::Presented)?;
        self.frames.push(HeadlessFrame {
            window,
            metrics: surface.metrics,
            clear,
            node: node.clone(),
            index: index.clone(),
            update: update.clone(),
        });
        Ok(FrameOutcome::Presented)
    }
}

enum ActiveRenderer {
    #[cfg(feature = "wgpu")]
    Wgpu(Box<WgpuRenderer>),
    Headless(HeadlessRenderer),
}

impl ActiveRenderer {
    fn register_image(&mut self, id: ImageId, image: ImageResource) {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.register_image(id, image),
            Self::Headless(renderer) => renderer.register_image(id, image),
        }
    }
    fn new_blocking() -> Result<Self, RenderError> {
        Self::new_blocking_with_options(RendererOptions::default())
    }

    fn new_blocking_with_options(options: RendererOptions) -> Result<Self, RenderError> {
        #[cfg(feature = "wgpu")]
        match WgpuRenderer::new_blocking_with_options(options) {
            Ok(renderer) => Ok(Self::Wgpu(Box::new(renderer))),
            Err(error) => Err(error),
        }
        #[cfg(not(feature = "wgpu"))]
        {
            let _ = options;
            Err(RenderError::BackendUnavailable("wgpu"))
        }
    }

    fn kind(&self) -> RendererKind {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(_) => RendererKind::Wgpu,
            Self::Headless(_) => RendererKind::Headless,
        }
    }

    fn attach_surface(
        &mut self,
        window: WindowId,
        target: SurfaceTarget,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.attach_surface(window, target, metrics),
            Self::Headless(renderer) => renderer.attach_surface(window, target, metrics),
        }
    }

    fn resize(&mut self, window: WindowId, metrics: SurfaceMetrics) -> Result<(), RenderError> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.resize(window, metrics),
            Self::Headless(renderer) => renderer.resize(window, metrics),
        }
    }

    fn detach_surface(&mut self, window: WindowId) {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.detach_surface(window),
            Self::Headless(renderer) => renderer.detach_surface(window),
        }
    }

    fn recover_surface(
        &mut self,
        window: WindowId,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.recover_surface(window, metrics),
            Self::Headless(renderer) => renderer.recover_surface(window, metrics),
        }
    }

    fn surface_phase(&self, window: WindowId) -> SurfacePhase {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.surface_phase(window),
            Self::Headless(renderer) => renderer.surface_phase(window),
        }
    }

    fn render_scene(
        &mut self,
        window: WindowId,
        node: &RenderNode,
        clear: Color,
        index: &RenderNodeIndex,
        update: &SceneUpdate,
    ) -> Result<FrameOutcome, RenderError> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.render_scene(window, node, clear, index, update),
            Self::Headless(renderer) => {
                ApplicationRenderer::render_scene(renderer, window, node, clear, index, update)
            }
        }
    }
}

/// Application-facing renderer facade. The selected concrete backend remains
/// private so adding a backend never expands or breaks the stable enum surface.
pub struct Renderer {
    inner: ActiveRenderer,
}

impl Renderer {
    pub fn new_blocking() -> Result<Self, RenderError> {
        ActiveRenderer::new_blocking().map(|inner| Self { inner })
    }

    pub fn new_blocking_with_options(options: RendererOptions) -> Result<Self, RenderError> {
        ActiveRenderer::new_blocking_with_options(options).map(|inner| Self { inner })
    }

    pub fn headless() -> Self {
        Self {
            inner: ActiveRenderer::Headless(HeadlessRenderer::new()),
        }
    }

    pub fn kind(&self) -> RendererKind {
        self.inner.kind()
    }

    pub fn register_image(&mut self, id: ImageId, image: ImageResource) {
        self.inner.register_image(id, image);
    }

    pub fn attach_surface(
        &mut self,
        window: WindowId,
        target: SurfaceTarget,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError> {
        self.inner.attach_surface(window, target, metrics)
    }

    pub fn resize(&mut self, window: WindowId, metrics: SurfaceMetrics) -> Result<(), RenderError> {
        self.inner.resize(window, metrics)
    }

    pub fn recover_surface(
        &mut self,
        window: WindowId,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError> {
        self.inner.recover_surface(window, metrics)
    }

    pub fn detach_surface(&mut self, window: WindowId) {
        self.inner.detach_surface(window);
    }

    pub fn surface_phase(&self, window: WindowId) -> SurfacePhase {
        self.inner.surface_phase(window)
    }

    pub fn render_scene(
        &mut self,
        window: WindowId,
        node: &RenderNode,
        clear: Color,
        index: &RenderNodeIndex,
        update: &SceneUpdate,
    ) -> Result<FrameOutcome, RenderError> {
        self.inner.render_scene(window, node, clear, index, update)
    }

    pub fn headless_frames(&self) -> Option<&[HeadlessFrame]> {
        match &self.inner {
            ActiveRenderer::Headless(renderer) => Some(renderer.frames()),
            #[cfg(feature = "wgpu")]
            _ => None,
        }
    }
}

impl ApplicationRenderer for Renderer {
    fn register_image(&mut self, id: ImageId, image: ImageResource) {
        Renderer::register_image(self, id, image);
    }

    fn attach_surface(
        &mut self,
        window: WindowId,
        target: SurfaceTarget,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError> {
        Renderer::attach_surface(self, window, target, metrics)
    }

    fn resize(&mut self, window: WindowId, metrics: SurfaceMetrics) -> Result<(), RenderError> {
        Renderer::resize(self, window, metrics)
    }

    fn detach_surface(&mut self, window: WindowId) {
        Renderer::detach_surface(self, window)
    }

    fn recover_surface(
        &mut self,
        window: WindowId,
        metrics: SurfaceMetrics,
    ) -> Result<(), RenderError> {
        Renderer::recover_surface(self, window, metrics)
    }

    fn surface_phase(&self, window: WindowId) -> SurfacePhase {
        Renderer::surface_phase(self, window)
    }

    fn render_scene(
        &mut self,
        window: WindowId,
        node: &RenderNode,
        clear: Color,
        index: &RenderNodeIndex,
        update: &SceneUpdate,
    ) -> Result<FrameOutcome, RenderError> {
        Renderer::render_scene(self, window, node, clear, index, update)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zui_core::{Color, Id, PhysicalSize, Rect, ScaleFactor};

    fn metrics(width: u32, height: u32) -> SurfaceMetrics {
        SurfaceMetrics::new(PhysicalSize { width, height }, ScaleFactor::default(), 1.0)
    }

    #[test]
    fn facade_exposes_headless_without_exposing_active_renderer() {
        let renderer = Renderer::headless();
        assert_eq!(renderer.kind(), RendererKind::Headless);
        assert_eq!(renderer.headless_frames().map(<[_]>::len), Some(0));
    }

    #[test]
    fn headless_renderer_uses_the_complete_surface_state_machine() {
        let window = WindowId(Id::new(1));
        let mut renderer = HeadlessRenderer::new();
        assert_eq!(renderer.surface_phase(window), SurfacePhase::Detached);

        renderer
            .attach_surface(window, SurfaceTarget::headless(), metrics(320, 180))
            .unwrap();
        assert_eq!(renderer.surface_phase(window), SurfacePhase::Attached);

        renderer.resize(window, metrics(640, 360)).unwrap();
        assert_eq!(renderer.surface_phase(window), SurfacePhase::Resized);

        renderer.resize(window, metrics(0, 0)).unwrap();
        assert_eq!(renderer.surface_phase(window), SurfacePhase::Resized);
        let outcome = renderer
            .render_scene(
                window,
                &RenderNode::for_widget(Rect::default()),
                Color::default(),
                &RenderNodeIndex::default(),
                &SceneUpdate::default(),
            )
            .unwrap();
        assert_eq!(outcome, FrameOutcome::Deferred(FrameDeferReason::Occluded));

        renderer.resize(window, metrics(640, 360)).unwrap();
        assert_eq!(renderer.surface_phase(window), SurfacePhase::Resized);

        renderer
            .surfaces
            .get_mut(&window)
            .unwrap()
            .lifecycle
            .transition(SurfacePhase::Deferred(FrameDeferReason::Timeout))
            .unwrap();
        assert_eq!(
            renderer.surface_phase(window),
            SurfacePhase::Deferred(FrameDeferReason::Timeout)
        );

        renderer
            .surfaces
            .get_mut(&window)
            .unwrap()
            .lifecycle
            .transition(SurfacePhase::Lost)
            .unwrap();
        renderer.recover_surface(window, metrics(640, 360)).unwrap();
        assert_eq!(renderer.surface_phase(window), SurfacePhase::Recovered);

        renderer
            .render_scene(
                window,
                &RenderNode::for_widget(Rect::default()),
                Color::default(),
                &RenderNodeIndex::default(),
                &SceneUpdate::default(),
            )
            .unwrap();
        assert_eq!(renderer.surface_phase(window), SurfacePhase::Presented);

        renderer.detach_surface(window);
        assert_eq!(renderer.surface_phase(window), SurfacePhase::Detached);
    }
}
