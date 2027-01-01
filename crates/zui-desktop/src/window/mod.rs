//! Desktop window lifecycle and input translation. No renderer dependency.
mod input;
mod native;
mod runner;
mod schedule;
#[cfg(feature = "software")]
mod software;

pub use runner::run;
#[cfg(feature = "software")]
pub use software::SoftwareSurface;

fn backend(error: impl std::fmt::Display) -> zui_render::platform::PlatformError {
    zui_render::platform::PlatformError::Backend(error.to_string())
}
