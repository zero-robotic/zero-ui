//! Engine-independent offscreen and window rendering contracts.
pub use crate::contract::{RenderError, RenderLimits};
use crate::paint::Scene;
use crate::platform::{NativeWindow, PlatformError};
pub use crate::target::{Frame, PixelBuffer};
use alloc::{boxed::Box, sync::Arc};

/// An offscreen renderer. Window presentation remains a separate platform service.
/// GPU implementations may read back for this interface; direct surface rendering
/// is provided separately and should be used by interactive applications.
pub trait OffscreenRenderer {
    fn render(&mut self, scene: &Scene, frame: Frame) -> Result<PixelBuffer, RenderError>;
}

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
    fn present(&mut self, scene: &Scene, frame: Frame) -> Result<Presentation, RenderError>;
}
