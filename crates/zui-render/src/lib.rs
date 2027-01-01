//! Engine-independent window rendering contracts.
use std::sync::Arc;
use zui_paint::{Frame, RenderLimits, Scene};
use zui_platform::{NativeWindow, PlatformError};

/// Creates a fresh presenter on connection, including after a window resume.
pub trait RendererFactory {
    fn create(
        &self,
        window: Arc<dyn NativeWindow>,
        limits: RenderLimits,
    ) -> Result<Box<dyn Presenter>, PlatformError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presentation {
    Presented,
    /// Request a delayed redraw without consuming application timers.
    Retry,
    /// Wait for the window system to request another redraw.
    Occluded,
}

/// Present a scene in logical coordinates using the frame's physical extent
/// and scale. The driver drops this object before releasing the window.
pub trait Presenter {
    fn set_glyph_error_policy(&mut self, _policy: zui_paint::GlyphErrorPolicy) {}
    fn glyph_preparation_stats(&self) -> Option<&zui_paint::GlyphPreparationStats> {
        None
    }
    fn present(&mut self, scene: &Scene, frame: Frame) -> Result<Presentation, PlatformError>;
}
