//! Shared validation budgets and failures. Independent of scene and target types.
use alloc::string::{String, ToString};
use core::fmt;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderLimits {
    pub max_pixels: u64,
    pub max_commands: usize,
    pub max_path_elements: usize,
    /// Combined depth of clips and isolated layers.
    pub max_scope_depth: usize,
    /// Conservative upper bound for blur spread plus shadow offset, in device pixels.
    pub max_filter_extent: u32,
    pub max_glyphs: usize,
    /// Embedded font source bytes per scene, deduplicated by source identity.
    /// Excludes externally managed sources and backend glyph caches.
    pub max_font_bytes: usize,
    pub max_images: usize,
    pub max_image_bytes: usize,
}

impl Default for RenderLimits {
    fn default() -> Self {
        Self {
            max_pixels: 16_777_216,
            max_commands: 100_000,
            max_path_elements: 1_000_000,
            max_scope_depth: 64,
            max_filter_extent: 1024,
            max_glyphs: 100_000,
            max_font_bytes: 64 * 1024 * 1024,
            max_images: 1_024,
            max_image_bytes: 64 * 1024 * 1024,
        }
    }
}

#[derive(Debug)]
pub enum RenderError {
    InvalidTarget,
    TargetTooLarge,
    InvalidGeometry,
    SceneTooComplex,
    UnbalancedScope,
    InvalidFont,
    DeviceLost,
    UnsupportedImage,
    Backend(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTarget => f.write_str("invalid target size or scale"),
            Self::TargetTooLarge => f.write_str("target exceeds pixel budget"),
            Self::InvalidGeometry => f.write_str("invalid drawing geometry"),
            Self::SceneTooComplex => f.write_str("scene exceeds rendering budget"),
            Self::UnbalancedScope => f.write_str("unbalanced clip or layer commands"),
            Self::UnsupportedImage => f.write_str("image drawing is unsupported by this backend"),
            Self::DeviceLost => f.write_str("render device lost"),
            Self::InvalidFont => f.write_str("invalid or unsupported font resource"),
            Self::Backend(message) => write!(f, "render backend: {message}"),
        }
    }
}
impl core::error::Error for RenderError {}

impl RenderError {
    pub fn backend(error: impl fmt::Display) -> Self {
        Self::Backend(error.to_string())
    }
}
