//! Explicit default desktop assembly, without global services.
pub use crate::application::{DesktopApplication, MessageApplication, Pages, Panel, WindowBuilder};
use std::sync::Arc;
use zui_core::api::text::TextError;
use zui_desktop::app::{Application, ViewApplication, ViewContext, WidgetHost};
pub use zui_desktop::app::{TreeError, TreeLimits};
use zui_desktop::layout::TaffyLayout;
use zui_desktop::text::ParleyText;

/// A desktop application ready for a custom driver or offscreen rendering.
pub trait DesktopHost<M>: Application {
    fn model(&self) -> &M;
    fn view_context(&self) -> ViewContext<'_>;
}

impl<M: ViewApplication> DesktopHost<M> for WidgetHost<M, TaffyLayout, ParleyText> {
    fn model(&self) -> &M {
        WidgetHost::model(self)
    }

    fn view_context(&self) -> ViewContext<'_> {
        WidgetHost::view_context(self)
    }
}

/// Owns the text service until it is moved into a host.
pub struct Desktop {
    text: ParleyText,
    limits: TreeLimits,
}
impl Default for Desktop {
    fn default() -> Self {
        #[cfg(feature = "system-fonts")]
        let text = ParleyText::with_system_fonts(Default::default());
        #[cfg(not(feature = "system-fonts"))]
        let text = ParleyText::default();
        Self {
            text,
            limits: TreeLimits::default(),
        }
    }
}
impl Desktop {
    /// Start a message-driven desktop application with ordinary Rust state.
    pub fn application<S, M>(state: S) -> DesktopApplication<S, M> {
        DesktopApplication::new(state)
    }

    /// Registers bundled fonts and returns the family names usable in text styles.
    pub fn register_font(&mut self, bytes: Arc<[u8]>) -> Result<Vec<String>, TextError> {
        self.text.register_font(bytes)
    }

    /// Resolves a preferred system font stack and appends platform fallbacks.
    #[cfg(feature = "system-fonts")]
    pub fn resolve_families(&mut self, preferred: &[&str]) -> Result<Vec<String>, TextError> {
        self.text.resolve_families(preferred)
    }

    pub fn with_limits(mut self, limits: TreeLimits) -> Self {
        self.limits = limits;
        self
    }
    /// Uses the standard layout service and, if enabled, the native clipboard.
    pub fn host<M: ViewApplication>(self, model: M) -> Result<impl DesktopHost<M>, TreeError> {
        let host = WidgetHost::new(model, TaffyLayout::default(), self.text, self.limits)?;
        #[cfg(feature = "clipboard")]
        let host = host.with_clipboard(zui_desktop::app::clipboard::NativeClipboard::default());
        Ok(host)
    }
    pub fn run<M: ViewApplication>(
        self,
        config: crate::platform::WindowConfig,
        renderer: &dyn zui_render::renderer::RendererFactory,
        model: M,
    ) -> Result<crate::platform::RunReport, Box<dyn std::error::Error>> {
        Ok(zui_desktop::app::run(config, renderer, self.host(model)?)?)
    }
}
