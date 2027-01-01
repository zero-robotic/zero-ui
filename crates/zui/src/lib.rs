//! Application and custom widget interfaces for ZUI.
//! Defaults to GPU and system fonts; use `default-features = false` for CPU-only apps.
//!
//! Runtime and adapter crates are separate integration dependencies. They are
//! not part of the application facade.
//!
//! ```compile_fail
//! use zui::core::Tree;
//! ```
//!
//! ```compile_fail
//! use zui::layout::TaffyLayout;
//! ```
//!
//! ```compile_fail
//! use zui::text::ParleyText;
//! ```
//!
//! ```compile_fail
//! use zui::widgets::virtualization;
//! ```

/// Portable contracts for composing views and writing custom widgets.
pub mod api {
    pub mod action {
        pub use zui_core::api::action::{
            ActionEvent, ActionId, ActionView, EditField, FieldEditor, ValueView, WidgetAction,
        };
    }
    pub mod clipboard {
        pub use zui_core::api::clipboard::{Clipboard, ClipboardData, ClipboardError};
    }
    pub mod event {
        pub use zui_core::api::event::{
            CaptureRequest, EventContext, EventGeometry, EventPhase, EventResponse, EventServices,
            FocusEntry, FocusNavigation, FocusNavigationResponse, FocusRequest, InputEvent, Key,
            KeyInput, Modifiers, PointerButton, ScrollDelta, TouchPhase, WidgetEvent,
        };
    }
    pub mod layout {
        pub use zui_core::api::layout::{
            Align, AvailableSpace, Dimension, Edges, Justify, LayoutBox, LayoutError, LayoutKind,
            LayoutStyle, MeasureInput, NodeId, Overflow, Track,
        };
    }
    pub mod text {
        pub use zui_core::api::text::{
            InlineObject, InteractiveTextLayout, ParagraphStyle, PositionMap, PositionedObject,
            RichChange, RichEdit, RichSelection, RichText, RichTextLayout, RichTextRequest,
            SpanStyle, StyleSpan, TextAffinity, TextAlign, TextDecoration, TextError, TextGeometry,
            TextGeometryError, TextLayout, TextLine, TextPosition, TextRequest, TextService,
            TextStyle, TextWidth, VisualDirection,
        };
    }
    pub mod view {
        pub use zui_core::api::view::{Key, View, ViewSpec};
    }
    pub mod widget {
        pub use zui_core::api::widget::{
            AnimationUpdate, ChildLayout, ChildViewport, Invalidation, LayoutTag, Lifecycle,
            MeasureContext, PaintContext, PrepareContext, TextInputState, Widget,
        };
    }
}

/// Application lifecycle, model updates and reactive state.
///
/// ```compile_fail
/// use zui::app::WidgetHost;
/// ```
///
/// ```compile_fail
/// fn raw_tree(context: &zui::app::ViewContext<'_>) {
///     let _ = context.tree;
/// }
/// ```
#[cfg(feature = "desktop")]
pub mod app {
    pub use zui_desktop::app::{
        Application, ApplicationError, TreeSlot, ViewAction, ViewApplication, ViewContext,
        ViewFocusRequest, ViewUpdate, run,
    };
    pub mod reactive {
        pub use zui_desktop::app::reactive::{
            Command, CommandError, Component, Connection, Emitter, Event, Events, FieldSource,
            FormErrors, FormField, FormSession, FormStatus, FormSubmission, PostError,
            ReactiveApplication, ReactiveField, RefreshDiagnostics, Region, RegionChanges, Signal,
            TaskSender, Tasks,
        };
    }
    pub mod state {
        pub use zui_core::state::{
            Batch, Computed, Disposal, Property, Read, Scope, ScopeToken, StateChange, WriteError,
            batch,
        };
    }
}

#[cfg(feature = "charts")]
pub mod extras {
    pub mod charts {
        pub use zui_extras::charts::{
            ChartRange, HistoryError, InvalidChartRange, MAX_SPARKLINE_SAMPLES, SeriesError,
            SparklineHistory, SparklineSeries, SparklineStyle, SparklineView,
        };
    }
    #[cfg(feature = "dashboard")]
    pub mod dashboard {
        pub use zui_extras::dashboard::{
            DashboardPanelView, MetricCardStyle, MetricCardView, MetricChange, MetricTone,
            PanelStyle,
        };
    }
}

#[cfg(feature = "image")]
pub mod image {
    pub use zui_image::{DecodeError, DecodeLimits, decode_png};
}

/// Offscreen and window rendering contracts for built-in and external engines.
///
/// ```no_run
/// # #[cfg(feature="desktop")]
/// # mod desktop_example {
/// use zui::{desktop::Desktop, render::RendererFactory};
///
/// fn run(factory: impl RendererFactory + 'static) -> Result<(), Box<dyn std::error::Error>> {
///     Desktop::application(())
///         .renderer(factory)
///         .update(|_, ()| {})
///         .view(|_, ui| ui.text("ZUI"))
///         .run()
/// }
/// # }
/// ```
pub mod render;

/// Custom drawing and image resources.
pub mod paint {
    pub use zui_render::paint::{
        BlendMode, Brush, Command, DashPattern, FillRule, Filter, FontResource, FontSynthesis,
        Glyph, GlyphRun, ImageError, ImageId, ImageLimits, ImageResource, ImageSampling, Layer,
        LineCap, LineJoin, Painter, Path, PathElement, Scene, StrokeStyle,
    };
}

/// Window configuration and events exposed to applications.
pub mod platform {
    pub use zui_render::platform::{
        EventWaker, ImeRequest, ImeSessionId, InputEvent, Key, KeyInput, Modifiers, NativeWindow,
        PlatformError, PointerButton, RunReport, ScrollDelta, TouchPhase, WindowAction,
        WindowConfig, WindowEvent, WindowMetrics,
    };
}

pub mod theme {
    pub use zui_widgets::theme::{
        ColorRole, ControlMetrics, Space, Theme, ThemeError, TypeRole, Typography,
    };
}

pub mod types {
    pub use zui_render::types::{Affine, Color, Extent, NodeId, Point, Rect, Size};
}

#[cfg(feature = "desktop")]
mod application;
#[cfg(feature = "desktop")]
pub mod desktop;
#[cfg(feature = "desktop")]
pub mod navigation;
#[cfg(feature = "desktop")]
pub mod ui;
pub mod widgets;

/// Common view, geometry and application contracts; controls stay in `widgets`.
pub mod prelude {
    pub use crate::api::{
        action::{ActionId, EditField},
        layout::{Dimension, Edges},
        view::View,
    };
    #[cfg(feature = "desktop")]
    pub use crate::app::{ViewAction, ViewApplication, state::batch};
    #[cfg(feature = "desktop")]
    pub use crate::desktop::Desktop;
    pub use crate::platform::WindowConfig;
    pub use crate::theme::{Theme, TypeRole};
    pub use crate::types::{Color, Point, Rect, Size};
    #[cfg(feature = "desktop")]
    pub use crate::ui::LayoutExt;
}
