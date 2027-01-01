//! Portable drawing commands and immutable resources.
mod image;
mod painter;
mod path;
mod scene;
mod shapes;
mod style;
#[cfg(test)]
mod tests;
mod text;

use crate::contract::{RenderError, RenderLimits};
pub use image::{ImageError, ImageId, ImageLimits, ImageResource};
pub use painter::Painter;
pub use path::{Path, PathElement};
pub use scene::{Command, ImageSampling, RegionalBudget, Scene};
pub use style::{
    BlendMode, Brush, DashPattern, FillRule, Filter, Layer, LineCap, LineJoin, StrokeStyle,
};
pub use text::{
    FontId, FontResource, FontSource, FontSynthesis, Glyph, GlyphRun, WeakFontResource,
    WeakFontSource,
};
