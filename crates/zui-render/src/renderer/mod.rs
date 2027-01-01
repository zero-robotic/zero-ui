//! Engine-independent offscreen and window rendering contracts.
mod coverage;
pub use crate::contract::{RenderError, RenderLimits};
use crate::paint::Scene;
use crate::platform::{NativeWindow, PlatformError};
pub use crate::target::{Frame, PixelBuffer};
use alloc::{boxed::Box, sync::Arc};
pub use coverage::Coverage;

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

/// Physical, half-open rectangle in the retained target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DamageRect {
    pub const fn full(frame: Frame) -> Self {
        Self {
            x: 0,
            y: 0,
            width: frame.extent.width,
            height: frame.extent.height,
        }
    }
    pub fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
    pub fn fits(self, frame: Frame) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= frame.extent.width.saturating_sub(self.x)
            && self.height <= frame.extent.height.saturating_sub(self.y)
    }
}

/// A regional scene uses the same absolute coordinates as a full scene.
/// It contains all overlapping paints in order, including unchanged content.
/// Empty regions reuse the last presented frame. Never apply a patch after a
/// missed presentation, resize, scale or background change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FrameDamage {
    #[default]
    Full,
    Regions(alloc::vec::Vec<DamageRect>),
}

impl FrameDamage {
    pub const MAX_REGIONS: usize = 8;
}

/// Present a scene in logical coordinates using the frame's physical extent
/// and scale. The driver drops this object before releasing the window.
pub trait Presenter {
    /// Opt in only when the full target can be retained.
    fn supports_updates(&self, _extent: crate::types::Extent) -> bool {
        false
    }
    fn present(
        &mut self,
        scene: &Scene,
        frame: Frame,
        damage: &FrameDamage,
    ) -> Result<Presentation, RenderError>;
}
