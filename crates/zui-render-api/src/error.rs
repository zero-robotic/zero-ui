//! Renderer error types.

use zui_core::WindowId;

use crate::{CustomLayerId, ImageId, SurfaceTransitionError};

#[derive(Debug)]
#[non_exhaustive]
pub enum RenderError {
    AdapterUnavailable,
    BackendUnavailable(&'static str),
    Backend(String),
    Device(String),
    Surface(String),
    SurfaceNotAttached(WindowId),
    SurfaceAlreadyAttached(WindowId),
    UnsupportedSurfaceTarget,
    InvalidSurfaceTransition(SurfaceTransitionError),
    SurfaceOutdated,
    SurfaceLost,
    InvalidCommand(String),
    MissingImage(ImageId),
    UnsupportedCustomLayer(CustomLayerId),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AdapterUnavailable => write!(f, "no compatible GPU adapter available"),
            Self::BackendUnavailable(backend) => {
                write!(f, "renderer backend `{backend}` is not compiled in")
            }
            Self::Backend(message) => write!(f, "renderer backend error: {message}"),
            Self::Device(message) => write!(f, "GPU device error: {message}"),
            Self::Surface(message) => write!(f, "surface error: {message}"),
            Self::SurfaceNotAttached(id) => write!(f, "surface {id:?} is not attached"),
            Self::SurfaceAlreadyAttached(id) => write!(f, "surface {id:?} is already attached"),
            Self::UnsupportedSurfaceTarget => {
                f.write_str("renderer does not support this surface target")
            }
            Self::InvalidSurfaceTransition(error) => error.fmt(f),
            Self::SurfaceOutdated => write!(f, "surface configuration is outdated"),
            Self::SurfaceLost => write!(f, "surface was lost"),
            Self::InvalidCommand(message) => write!(f, "invalid paint command: {message}"),
            Self::MissingImage(id) => write!(f, "image resource {id:?} is not registered"),
            Self::UnsupportedCustomLayer(id) => write!(
                f,
                "custom layer {id:?} is not supported by the selected renderer backend"
            ),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<SurfaceTransitionError> for RenderError {
    fn from(error: SurfaceTransitionError) -> Self {
        Self::InvalidSurfaceTransition(error)
    }
}
