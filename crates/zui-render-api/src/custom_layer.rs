use zui_core::{PhysicalSize, Rect, ScaleFactor};

/// Stable identity of a renderer-managed custom layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CustomLayerId(pub u64);

/// Controls whether a custom layer is rendered only after invalidation or on
/// every presentation opportunity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CustomLayerFrameMode {
    #[default]
    OnDemand,
    Continuous,
}

/// Alpha contract of the texture produced by a custom layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CustomLayerAlphaMode {
    /// The layer covers every pixel. Backends may skip final alpha blending.
    Opaque,
    /// RGB values have already been multiplied by alpha.
    #[default]
    Premultiplied,
}

/// Color encoding of a custom layer's composited color texture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CustomLayerColorSpace {
    #[default]
    Srgb,
    LinearSrgb,
}

/// Backend-neutral allocation and scheduling contract for a custom layer.
/// Native graphics API details live in backend extension crates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CustomLayerOptions {
    pub frame_mode: CustomLayerFrameMode,
    pub alpha_mode: CustomLayerAlphaMode,
    pub color_space: CustomLayerColorSpace,
    /// Number of color samples requested inside the layer. The backend
    /// resolves multisampled content before normal UI composition.
    pub sample_count: u8,
    pub depth_bits: u8,
    pub stencil_bits: u8,
}

impl Default for CustomLayerOptions {
    fn default() -> Self {
        Self {
            frame_mode: CustomLayerFrameMode::OnDemand,
            alpha_mode: CustomLayerAlphaMode::Premultiplied,
            color_space: CustomLayerColorSpace::Srgb,
            sample_count: 1,
            depth_bits: 24,
            stencil_bits: 8,
        }
    }
}

impl CustomLayerOptions {
    pub fn with_frame_mode(mut self, frame_mode: CustomLayerFrameMode) -> Self {
        self.frame_mode = frame_mode;
        self
    }

    pub fn with_alpha_mode(mut self, alpha_mode: CustomLayerAlphaMode) -> Self {
        self.alpha_mode = alpha_mode;
        self
    }

    pub fn with_color_space(mut self, color_space: CustomLayerColorSpace) -> Self {
        self.color_space = color_space;
        self
    }

    pub fn with_sample_count(mut self, sample_count: u8) -> Self {
        self.sample_count = sample_count.max(1);
        self
    }

    pub fn with_depth_stencil(mut self, depth_bits: u8, stencil_bits: u8) -> Self {
        self.depth_bits = depth_bits;
        self.stencil_bits = stencil_bits;
        self
    }
}

/// Physical target information supplied whenever a custom layer is created or
/// resized. Applications render in physical pixels and receive the logical
/// bounds separately for input-coordinate conversion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CustomLayerTarget {
    pub physical_size: PhysicalSize,
    pub logical_bounds: Rect,
    pub scale_factor: ScaleFactor,
}

/// Scheduling result returned by a native custom-layer callback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CustomLayerStatus {
    /// Reuse the last completed texture until explicitly invalidated.
    #[default]
    Ready,
    /// Request another frame after the current texture has been composited.
    Continue,
}
