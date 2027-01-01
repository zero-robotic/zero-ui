//! Select the enabled engines at the desktop assembly boundary.
pub use zui_render::renderer::{Presentation, Presenter, RendererFactory};
mod builtin;
pub use builtin::Renderer;
#[cfg(feature = "software")]
mod software;
#[cfg(feature = "software")]
pub use software::Software;
#[cfg(feature = "skia")]
pub use zui_render_skia::SkiaRenderer;
