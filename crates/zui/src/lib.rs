//! Application-facing facade. Low-level crates remain usable independently.
//! Defaults to GPU and system fonts; use `default-features = false` for CPU-only apps.
pub use zui_api as api;
#[cfg(feature = "desktop")]
pub use zui_app as app;
pub use zui_core as core;
#[cfg(feature = "charts")]
pub use zui_extras as extras;
#[cfg(feature = "image")]
pub use zui_image as image;
#[cfg(feature = "desktop")]
pub use zui_layout as layout;
pub use zui_paint as paint;
pub use zui_platform as platform;
#[cfg(feature = "desktop")]
pub use zui_text as text;
pub use zui_theme as theme;
pub use zui_types as types;
pub use zui_widgets as widgets;
#[cfg(feature = "desktop")]
pub mod desktop;

/// Common view, geometry and application contracts; controls stay in `widgets`.
pub mod prelude {
    pub use crate::api::{
        action::ActionId,
        layout::{Dimension, Edges},
        view::View,
    };
    #[cfg(feature = "desktop")]
    pub use crate::app::{Backend, ViewAction, ViewApplication};
    #[cfg(feature = "desktop")]
    pub use crate::desktop::Desktop;
    pub use crate::platform::WindowConfig;
    pub use crate::theme::{Theme, TypeRole};
    pub use crate::types::{Color, Point, Rect, Size};
}
