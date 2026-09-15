//! Backend-neutral scene, resource, surface, and custom-layer contracts.
//!
//! Application and widget code depend on this crate's data model. Concrete
//! GPU backends consume it through the hidden `spi` module; no native graphics
//! API object is exposed by the stable contract.

mod custom_layer;
mod error;
mod paint;
mod types;

pub use error::RenderError;
pub use paint::{ClipShape, FillRule, IconPath, PaintCommand, PathCommand};
#[cfg(feature = "test-support")]
pub use types::test_support;
pub use types::{
    measure_text, text_font_size, text_metrics, text_run_metrics, DirtyFlags, DirtyRegionSet,
    FrameDeferReason, FrameOutcome, ImageId, ImageResource, RenderNode, RenderNodeBuilder,
    RenderNodeId, RenderNodeIndex, RendererOptions, SceneUpdate, SurfaceLifecycle, SurfaceMetrics,
    SurfacePhase, SurfaceTransitionError, TextMetrics, TextRasterizationOptions, TextRunMetrics,
    Transform,
};

/// Backend implementation hooks. The public `zui-render` facade does not
/// re-export this module, keeping backend construction and text internals out
/// of the application-facing API.
#[doc(hidden)]
pub mod spi {
    use std::sync::Arc;

    pub use crate::paint::transform_clip_shape;
    pub use crate::types::{text_buffer_for_backend, text_system, with_text_system, TextSystem};
    use crate::{PaintCommand, RenderNode};

    /// Shares immutable command storage with a backend cache without exposing
    /// the retained tree's copy-on-write representation to applications.
    pub fn render_node_commands(node: &RenderNode) -> Arc<Vec<PaintCommand>> {
        Arc::clone(&node.commands)
    }

    #[cfg(feature = "test-support")]
    pub fn shares_command_storage(left: &RenderNode, right: &RenderNode) -> bool {
        Arc::ptr_eq(&left.commands, &right.commands)
    }

    #[cfg(feature = "test-support")]
    pub fn shares_child_storage(left: &RenderNode, right: &RenderNode) -> bool {
        Arc::ptr_eq(&left.children, &right.children)
    }
}
pub use custom_layer::{
    CustomLayerAlphaMode, CustomLayerColorSpace, CustomLayerFrameMode, CustomLayerId,
    CustomLayerOptions, CustomLayerStatus, CustomLayerTarget,
};
