//! Application-facing renderer facade and startup-time backend selection.
//!
//! Backend implementation crates are private dependencies of this facade.
//! Application code sees one lifecycle and one error surface regardless of
//! which backend is selected at build time.
//!
//! The stable root is intentionally limited to [`Renderer`],
//! [`RendererOptions`], and [`RenderError`]. Lower-level contracts are grouped
//! by purpose instead of being re-exported into the root.
//!
//! ```compile_fail
//! use zui_render::{ImageId, RenderNode, SurfaceMetrics};
//! ```

#[cfg(any(test, feature = "test-support"))]
use std::collections::HashMap;

use zui_core::{Color, WindowId};
use zui_platform::SurfaceTarget;
#[cfg(any(test, feature = "test-support"))]
use zui_platform::SurfaceTargetKind;
pub use zui_render_api::{RenderError, RendererOptions};
#[cfg(feature = "wgpu")]
use zui_render_wgpu::WgpuRenderer;

/// Renderer-managed resource identifiers and upload payloads.
pub mod resource {
    pub use zui_render_api::{ImageId, ImageResource};
}

/// Backend-neutral presentation surface state and frame outcomes.
pub mod surface {
    pub use zui_render_api::{
        FrameDeferReason, FrameOutcome, SurfaceLifecycle, SurfaceMetrics, SurfacePhase,
        SurfaceTransitionError,
    };
}

/// Low-level renderer driver protocol.
///
/// This module exists for `zui-app`, backend conformance work, and custom
/// integrations. Unlike the three root facade types, it is not frozen as the
/// ordinary application API.
pub mod driver {
    use zui_core::{Color, WindowId};
    use zui_platform::SurfaceTarget;

    use crate::{
        resource::{ImageId, ImageResource},
        surface::{FrameOutcome, SurfaceMetrics, SurfacePhase},
        RenderError,
    };

    pub use zui_render_api::{
        ClipShape, CustomLayerId, DirtyFlags, DirtyRegionSet, FillRule, IconPath, PaintCommand,
        PathCommand, RenderNode, RenderNodeBuilder, RenderNodeId, RenderNodeIndex, SceneUpdate,
        Transform,
    };

    /// Backend-neutral renderer lifecycle consumed by `zui-app`.
    ///
    /// Implementations remain private to backend crates. This trait deliberately
    /// contains no native graphics API handles or concrete backend identity.
    pub trait RendererBackend {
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
}

use driver::{RenderNode, RenderNodeIndex, RendererBackend, SceneUpdate};
use resource::{ImageId, ImageResource};
#[cfg(any(test, feature = "test-support"))]
use surface::{FrameDeferReason, SurfaceLifecycle};
use surface::{FrameOutcome, SurfaceMetrics, SurfacePhase};

/// Private deterministic renderer used by the opt-in testing API.
#[cfg(any(test, feature = "test-support"))]
#[derive(Default)]
struct RecordingRenderer {
    surfaces: HashMap<WindowId, HeadlessSurface>,
    images: HashMap<ImageId, ImageResource>,
    frames: Vec<testing::RecordedFrame>,
}

#[cfg(any(test, feature = "test-support"))]
struct HeadlessSurface {
    _target: SurfaceTarget,
    metrics: SurfaceMetrics,
    lifecycle: SurfaceLifecycle,
}

#[cfg(any(test, feature = "test-support"))]
impl RecordingRenderer {
    fn new() -> Self {
        Self::default()
    }

    fn frames(&self) -> &[testing::RecordedFrame] {
        &self.frames
    }

    fn image_count(&self) -> usize {
        self.images.len()
    }
}

#[cfg(any(test, feature = "test-support"))]
impl RendererBackend for RecordingRenderer {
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
        self.frames.push(testing::RecordedFrame {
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

#[cfg_attr(
    all(not(feature = "wgpu"), not(any(test, feature = "test-support"))),
    allow(dead_code)
)]
enum ActiveRenderer {
    #[cfg(feature = "wgpu")]
    Wgpu(Box<WgpuRenderer>),
    #[cfg(any(test, feature = "test-support"))]
    Recording(RecordingRenderer),
    #[cfg(all(not(feature = "wgpu"), not(any(test, feature = "test-support"))))]
    Unavailable,
}

#[cfg_attr(
    all(not(feature = "wgpu"), not(any(test, feature = "test-support"))),
    allow(unused_variables)
)]
impl ActiveRenderer {
    fn register_image(&mut self, id: ImageId, image: ImageResource) {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.register_image(id, image),
            #[cfg(any(test, feature = "test-support"))]
            Self::Recording(renderer) => renderer.register_image(id, image),
            #[cfg(all(not(feature = "wgpu"), not(any(test, feature = "test-support"))))]
            Self::Unavailable => unreachable!("unavailable renderer cannot be constructed"),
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
            Err(RenderError::Initialization(
                "no renderer implementation is compiled in".into(),
            ))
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
            #[cfg(any(test, feature = "test-support"))]
            Self::Recording(renderer) => renderer.attach_surface(window, target, metrics),
            #[cfg(all(not(feature = "wgpu"), not(any(test, feature = "test-support"))))]
            Self::Unavailable => unreachable!("unavailable renderer cannot be constructed"),
        }
    }

    fn resize(&mut self, window: WindowId, metrics: SurfaceMetrics) -> Result<(), RenderError> {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.resize(window, metrics),
            #[cfg(any(test, feature = "test-support"))]
            Self::Recording(renderer) => renderer.resize(window, metrics),
            #[cfg(all(not(feature = "wgpu"), not(any(test, feature = "test-support"))))]
            Self::Unavailable => unreachable!("unavailable renderer cannot be constructed"),
        }
    }

    fn detach_surface(&mut self, window: WindowId) {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.detach_surface(window),
            #[cfg(any(test, feature = "test-support"))]
            Self::Recording(renderer) => renderer.detach_surface(window),
            #[cfg(all(not(feature = "wgpu"), not(any(test, feature = "test-support"))))]
            Self::Unavailable => unreachable!("unavailable renderer cannot be constructed"),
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
            #[cfg(any(test, feature = "test-support"))]
            Self::Recording(renderer) => renderer.recover_surface(window, metrics),
            #[cfg(all(not(feature = "wgpu"), not(any(test, feature = "test-support"))))]
            Self::Unavailable => unreachable!("unavailable renderer cannot be constructed"),
        }
    }

    fn surface_phase(&self, window: WindowId) -> SurfacePhase {
        match self {
            #[cfg(feature = "wgpu")]
            Self::Wgpu(renderer) => renderer.surface_phase(window),
            #[cfg(any(test, feature = "test-support"))]
            Self::Recording(renderer) => renderer.surface_phase(window),
            #[cfg(all(not(feature = "wgpu"), not(any(test, feature = "test-support"))))]
            Self::Unavailable => unreachable!("unavailable renderer cannot be constructed"),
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
            #[cfg(any(test, feature = "test-support"))]
            Self::Recording(renderer) => {
                RendererBackend::render_scene(renderer, window, node, clear, index, update)
            }
            #[cfg(all(not(feature = "wgpu"), not(any(test, feature = "test-support"))))]
            Self::Unavailable => unreachable!("unavailable renderer cannot be constructed"),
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
}

impl RendererBackend for Renderer {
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

/// Opt-in deterministic renderer utilities for tests and examples.
///
/// This module is absent from normal builds so recording internals cannot
/// become part of the application-facing renderer contract accidentally.
#[cfg(any(test, feature = "test-support"))]
pub mod testing {
    use super::*;

    #[cfg(feature = "test-support")]
    pub use zui_render_api::test_support::assert_surface_lifecycle_contract;

    #[derive(Clone)]
    pub struct RecordedFrame {
        pub window: WindowId,
        pub metrics: SurfaceMetrics,
        pub clear: Color,
        pub node: RenderNode,
        pub index: RenderNodeIndex,
        pub update: SceneUpdate,
    }

    pub fn recording_renderer() -> Renderer {
        Renderer {
            inner: ActiveRenderer::Recording(RecordingRenderer::new()),
        }
    }

    pub fn recorded_frames(renderer: &Renderer) -> Option<&[RecordedFrame]> {
        match &renderer.inner {
            ActiveRenderer::Recording(renderer) => Some(renderer.frames()),
            #[cfg(feature = "wgpu")]
            _ => None,
        }
    }

    pub fn recorded_image_count(renderer: &Renderer) -> Option<usize> {
        match &renderer.inner {
            ActiveRenderer::Recording(renderer) => Some(renderer.image_count()),
            #[cfg(feature = "wgpu")]
            _ => None,
        }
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
    fn facade_exposes_recording_only_through_test_support() {
        let renderer = testing::recording_renderer();
        assert_eq!(testing::recorded_frames(&renderer).map(<[_]>::len), Some(0));
    }

    #[test]
    fn recording_renderer_uses_the_complete_surface_state_machine() {
        let window = WindowId(Id::new(1));
        let mut renderer = RecordingRenderer::new();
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
