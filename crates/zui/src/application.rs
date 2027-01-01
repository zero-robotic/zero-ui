//! Desktop startup for an ordinary Rust model and typed messages.
use crate::{
    desktop::{Desktop, DesktopHost},
    platform::{WindowConfig, WindowEvent, WindowMetrics},
    theme::Theme,
    types::Size,
    ui::{MessageRoutes, Ui},
};
use std::{error::Error, sync::Arc, time::Duration};
use zui_core::api::{action::ActionEvent, text::TextError, view::View};
use zui_desktop::app::{ViewAction, ViewApplication, ViewContext};
use zui_render::renderer::{RenderLimits, RendererFactory};

pub struct DesktopApplication<S, M, U = (), V = ()> {
    settings: Settings,
    state: S,
    update: U,
    view: V,
    marker: std::marker::PhantomData<fn() -> M>,
}

struct Settings {
    desktop: Desktop,
    window: WindowConfig,
    limits: RenderLimits,
    renderer: Option<Box<dyn RendererFactory>>,
    theme: Theme,
    families: Option<Vec<String>>,
}

type Prepared<S, M, U, V> = (Settings, MessageApplication<S, M, U, V>);

impl<S, M> DesktopApplication<S, M> {
    pub(crate) fn new(state: S) -> Self {
        Self {
            settings: Settings {
                desktop: Desktop::default(),
                window: WindowConfig::default(),
                limits: Default::default(),
                renderer: None,
                theme: Theme::desktop_dark(),
                families: None,
            },
            state,
            update: (),
            view: (),
            marker: std::marker::PhantomData,
        }
    }
}

impl<S, M, U, V> DesktopApplication<S, M, U, V> {
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.settings.window.title = title.into();
        self
    }

    pub fn size(mut self, width: f64, height: f64) -> Self {
        self.settings.window.size = Size::new(width, height);
        self
    }

    /// Select the renderer for this window.
    pub fn renderer(mut self, renderer: impl RendererFactory + 'static) -> Self {
        self.settings.renderer = Some(Box::new(renderer));
        self
    }

    pub fn render_limits(mut self, limits: RenderLimits) -> Self {
        self.settings.limits = limits;
        self
    }

    pub fn theme(mut self, theme: Theme) -> Self {
        self.settings.theme = theme;
        self
    }

    /// Register a bundled font and use its family names in the default UI.
    pub fn font(mut self, bytes: Arc<[u8]>) -> Result<Self, TextError> {
        let families = self.settings.desktop.register_font(bytes)?;
        self.settings
            .families
            .get_or_insert_with(Vec::new)
            .extend(families);
        Ok(self)
    }

    pub fn update<F: Fn(&mut S, M)>(self, update: F) -> DesktopApplication<S, M, F, V> {
        DesktopApplication {
            settings: self.settings,
            state: self.state,
            update,
            view: self.view,
            marker: self.marker,
        }
    }

    pub fn view<F: Fn(&S, &Ui<'_, M>) -> View>(self, view: F) -> DesktopApplication<S, M, U, F> {
        DesktopApplication {
            settings: self.settings,
            state: self.state,
            update: self.update,
            view,
            marker: self.marker,
        }
    }
}

impl<S, M: 'static, U: Fn(&mut S, M), V: Fn(&S, &Ui<'_, M>) -> View>
    DesktopApplication<S, M, U, V>
{
    fn assemble(mut self) -> Result<Prepared<S, M, U, V>, TextError> {
        let families = match self.settings.families.take() {
            Some(families) => families,
            #[cfg(feature = "system-fonts")]
            None => self.settings.desktop.resolve_families(&[])?,
            #[cfg(not(feature = "system-fonts"))]
            None => Vec::new(),
        };
        let mut application = MessageApplication::new(
            self.state,
            self.settings.theme.clone(),
            families,
            self.update,
            self.view,
        );
        application.limits = self.settings.limits;
        Ok((self.settings, application))
    }

    pub fn host(self) -> Result<impl DesktopHost<MessageApplication<S, M, U, V>>, Box<dyn Error>> {
        let (settings, application) = self.assemble()?;
        Ok(settings.desktop.host(application)?)
    }

    pub fn run(self) -> Result<(), Box<dyn Error>> {
        let (settings, application) = self.assemble()?;
        let renderer: &dyn RendererFactory = match settings.renderer.as_deref() {
            Some(factory) => factory,
            None => {
                crate::render::Renderer::preferred().ok_or("select a renderer with .renderer()")?
            }
        };
        settings
            .desktop
            .run(settings.window, renderer, application)?;
        Ok(())
    }
}

pub struct MessageApplication<S, M, U, V> {
    theme: Theme,
    families: Vec<String>,
    state: S,
    update: U,
    view: V,
    limits: RenderLimits,
    routes: MessageRoutes<M>,
    window_event: fn(&mut S, WindowEvent, WindowMetrics, Duration) -> ViewAction,
    background: crate::types::Color,
}

impl<S, M, U, V> MessageApplication<S, M, U, V> {
    /// Assemble a routed model for an existing desktop, test host or custom driver.
    pub fn new(state: S, theme: Theme, families: Vec<String>, update: U, view: V) -> Self {
        Self {
            state,
            theme,
            families,
            update,
            view,
            limits: Default::default(),
            routes: MessageRoutes::default(),
            background: crate::types::Color::BLACK,
            window_event: |_, event, _, _| {
                if event == WindowEvent::CloseRequested {
                    ViewAction::exit()
                } else {
                    ViewAction::default()
                }
            },
        }
    }

    /// Replace default close handling with the model's window lifecycle handler.
    pub fn on_window_event(
        mut self,
        handler: fn(&mut S, WindowEvent, WindowMetrics, Duration) -> ViewAction,
    ) -> Self {
        self.window_event = handler;
        self
    }

    pub fn background_color(mut self, color: crate::types::Color) -> Self {
        self.background = color;
        self
    }

    pub fn state(&self) -> &S {
        &self.state
    }
}

impl<S, M: 'static, U: Fn(&mut S, M), V: Fn(&S, &Ui<'_, M>) -> View> ViewApplication
    for MessageApplication<S, M, U, V>
{
    type Message = M;
    fn render_limits(&self) -> RenderLimits {
        self.limits
    }

    fn view(&self) -> View {
        self.routes.view(&self.theme, &self.families, |ui| {
            (self.view)(&self.state, ui)
        })
    }

    fn view_committed(&mut self) {
        self.routes.commit();
    }

    fn map_action_with_tree(&self, event: &ActionEvent, tree: &ViewContext<'_>) -> Option<M> {
        self.routes.resolve(event, tree)
    }

    fn message(&mut self, message: M) -> ViewAction {
        (self.update)(&mut self.state, message);
        ViewAction::rebuild()
    }

    fn update(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> ViewAction {
        (self.window_event)(&mut self.state, event, metrics, elapsed)
    }

    fn background(&self) -> crate::types::Color {
        self.background
    }
}
