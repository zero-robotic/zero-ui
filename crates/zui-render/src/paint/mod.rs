//! Portable drawing commands. This crate never imports a renderer or widget.

mod damage;
mod path;
mod scene;
mod shapes;
mod target;
pub use damage::{DamageConfig, DamageStats};

pub use path::{Path, PathElement};
pub use scene::{Command, ImageSampling, Painter, Scene};
pub use target::{Frame, OffscreenRenderer, PixelBuffer, RenderError, RenderLimits};
mod text;
pub use text::{
    FontId, FontResource, FontSource, FontSynthesis, Glyph, GlyphErrorPolicy, GlyphIssue,
    GlyphIssueKind, GlyphPreparationStats, GlyphRun, WeakFontResource, WeakFontSource,
};

mod image;
pub use image::{ImageError, ImageId, ImageLimits, ImageResource};
