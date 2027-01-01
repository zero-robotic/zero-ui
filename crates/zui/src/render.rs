//! Select the enabled engines at the desktop assembly boundary.
pub use zui_render::renderer::{
    DamageRect, Frame, FrameDamage, OffscreenRenderer, PixelBuffer, Presentation, Presenter,
    RenderError, RenderLimits, RendererFactory,
};
#[cfg(feature = "desktop")]
mod builtin;
#[cfg(feature = "desktop")]
pub use builtin::Renderer;
#[cfg(feature = "software")]
mod software;
#[cfg(feature = "software")]
pub use software::Software;
#[cfg(feature = "skia")]
pub use zui_render_skia::SkiaRenderer;
