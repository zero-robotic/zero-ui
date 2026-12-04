//! Explicit default desktop assembly, without global services.
use crate::{
    app::{self, ViewApplication, WidgetHost},
    core::{TreeError, TreeLimits},
    layout::TaffyLayout,
    text::ParleyText,
};

pub type DesktopHost<M> = WidgetHost<M, TaffyLayout, ParleyText>;

/// Owns the text service until it is moved into a host. Register fonts through
/// `text_mut` when system font discovery is disabled.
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
    pub fn text_mut(&mut self) -> &mut ParleyText {
        &mut self.text
    }
    pub fn with_limits(mut self, limits: TreeLimits) -> Self {
        self.limits = limits;
        self
    }
    /// Uses the standard layout service and, if enabled, the native clipboard.
    pub fn host<M: ViewApplication>(self, model: M) -> Result<DesktopHost<M>, TreeError> {
        let host = WidgetHost::new(model, TaffyLayout::default(), self.text, self.limits)?;
        #[cfg(feature = "clipboard")]
        let host = host.with_clipboard(app::clipboard::NativeClipboard::default());
        Ok(host)
    }
    pub fn run<M: ViewApplication>(
        self,
        config: crate::platform::WindowConfig,
        backend: app::Backend,
        model: M,
    ) -> Result<crate::platform::RunReport, Box<dyn std::error::Error>> {
        Ok(app::run(config, backend, self.host(model)?)?)
    }
}
