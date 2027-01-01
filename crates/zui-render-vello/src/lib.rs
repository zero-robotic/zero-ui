//! Vello adapters for portable ZUI scenes.
mod damage;
mod glyph;
pub use damage::{DamageConfig, DamageStats};
pub use glyph::{GlyphErrorPolicy, GlyphIssue, GlyphIssueKind, GlyphPreparationStats};
#[cfg(any(feature = "cpu", feature = "gpu"))]
mod common;
#[cfg(feature = "cpu")]
mod cpu;
#[cfg(feature = "cpu")]
pub use cpu::{CpuRenderer, RetainedCpuRenderer};
#[cfg(feature = "gpu")]
mod gpu;
#[cfg(feature = "gpu")]
pub use gpu::{GpuRenderer, GpuSurface};
#[cfg(any(feature = "cpu", feature = "gpu"))]
mod presenter;
#[cfg(feature = "cpu")]
pub use presenter::CpuPresenter;
#[cfg(feature = "gpu")]
pub use presenter::Gpu;
