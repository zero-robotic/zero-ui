//! Shared desktop assembly for message-driven and reactive applications.
use crate::{
    app::{
        reactive::{Component, ReactiveApplication, Region},
        state::Scope,
    },
    desktop::{Desktop, DesktopHost},
    navigation::{Route, Router},
    platform::{WindowConfig, WindowEvent, WindowMetrics},
    theme::Theme,
    types::Size,
    ui::{MessageRoutes, ReactiveUi, Ui},
};
use std::{error::Error, sync::Arc, time::Duration};
use zui_core::api::{action::ActionEvent, text::TextError, view::View};
use zui_desktop::app::{ViewAction, ViewApplication, ViewContext};
use zui_render::renderer::{RenderLimits, RendererFactory};

pub type DesktopApplication<S, M, U = (), V = ()> = WindowBuilder<Messages<S, M, U, V>>;

pub struct WindowBuilder<A> {
    settings: Settings,
    app: A,
}

pub struct Messages<S, M, U, V> {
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
        Self::configure(Messages {
            state,
            update: (),
            view: (),
            marker: std::marker::PhantomData,
        })
    }
}

impl<A> WindowBuilder<A> {
    fn configure(app: A) -> Self {
        Self {
            settings: Settings {
                desktop: Desktop::default(),
                window: WindowConfig::default(),
                limits: Default::default(),
                renderer: None,
                theme: Theme::desktop_dark(),
                families: None,
            },
            app,
        }
    }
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
}

impl Settings {
    fn fonts(&mut self) -> Result<Vec<String>, TextError> {
        match self.families.take() {
            Some(families) => Ok(families),
            #[cfg(feature = "system-fonts")]
            None => self.desktop.resolve_families(&[]),
            #[cfg(not(feature = "system-fonts"))]
            None => Ok(Vec::new()),
        }
    }
    fn run(self, application: impl ViewApplication) -> Result<(), Box<dyn Error>> {
        let renderer: &dyn RendererFactory = match self.renderer.as_deref() {
            Some(factory) => factory,
            None => {
                crate::render::Renderer::preferred().ok_or("select a renderer with .renderer()")?
            }
        };
        self.desktop.run(self.window, renderer, application)?;
        Ok(())
    }
}

impl<S, M, U, V> DesktopApplication<S, M, U, V> {
    pub fn update<F: Fn(&mut S, M)>(self, update: F) -> DesktopApplication<S, M, F, V> {
        WindowBuilder {
            settings: self.settings,
            app: Messages {
                update,
                state: self.app.state,
                view: self.app.view,
                marker: self.app.marker,
            },
        }
    }
    pub fn view<F: Fn(&S, &Ui<'_, M>) -> View>(self, view: F) -> DesktopApplication<S, M, U, F> {
        WindowBuilder {
            settings: self.settings,
            app: Messages {
                view,
                state: self.app.state,
                update: self.app.update,
                marker: self.app.marker,
            },
        }
    }
}

impl<S, M: 'static, U: Fn(&mut S, M), V: Fn(&S, &Ui<'_, M>) -> View>
    DesktopApplication<S, M, U, V>
{
    fn assemble(mut self) -> Result<Prepared<S, M, U, V>, TextError> {
        let families = self.settings.fonts()?;
        let mut application = MessageApplication::new(
            self.app.state,
            self.settings.theme.clone(),
            families,
            self.app.update,
            self.app.view,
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
        settings.run(application)
    }
}

/// Root of a reactive window. Business state is held by the captured properties.
pub struct Panel {
    root: Region,
    limits: RenderLimits,
}
impl Component for Panel {
    fn view(&self) -> View {
        self.root.view()
    }
    fn render_limits(&self) -> RenderLimits {
        self.limits
    }
}

pub struct Reactive<F>(F);

impl Desktop {
    /// Describe controls once. Each resulting region observes its own state.
    ///
    /// ```no_run
    /// use zui::{desktop::Desktop, ui::LayoutExt, widgets::NumericRange};
    ///
    /// fn main() -> Result<(), Box<dyn std::error::Error>> {
    ///     Desktop::reactive(|ui| {
    ///         let enabled = ui.state(true);
    ///         let volume = ui.state(50.0);
    ///         let range = NumericRange::new(0.0, 100.0, 1.0).unwrap();
    ///         let slider = ui.slider(range).bind(&volume).enabled(&enabled);
    ///         let reset = ui.button("重置").enabled(&enabled);
    ///         ui.connect(reset.clicked(), slider.set_to(50.0));
    ///
    ///         ui.column([
    ///             ui.checkbox("允许编辑").bind(&enabled).build(),
    ///             slider.build(),
    ///             ui.number_input(range).bind(&volume).enabled(&enabled).build(),
    ///             ui.display(&volume, |v| format!("音量 {v:.0}%")),
    ///             reset.build(),
    ///         ]).gap(12.0)
    ///     })
    ///     .title("音量设置")
    ///     .size(360.0, 260.0)
    ///     .run()
    /// }
    /// ```
    pub fn reactive<F: FnOnce(&ReactiveUi<'_, Panel>) -> Region>(
        build: F,
    ) -> WindowBuilder<Reactive<F>> {
        WindowBuilder::configure(Reactive(build))
    }
}

impl<F: FnOnce(&ReactiveUi<'_, Panel>) -> Region> WindowBuilder<Reactive<F>> {
    fn assemble(mut self) -> Result<(Settings, ReactiveApplication<Panel>), TextError> {
        let families = self.settings.fonts()?;
        let theme = self.settings.theme.clone();
        let limits = self.settings.limits;
        let build = self.app.0;
        let app = ReactiveApplication::new(|scope, events| {
            let ui = ReactiveUi::new(scope, events, families).with_theme(move || theme.clone());
            Panel {
                root: ui.root(build(&ui)),
                limits,
            }
        });
        Ok((self.settings, app))
    }
    pub fn host(self) -> Result<impl DesktopHost<ReactiveApplication<Panel>>, Box<dyn Error>> {
        let (settings, application) = self.assemble()?;
        Ok(settings.desktop.host(application)?)
    }
    pub fn run(self) -> Result<(), Box<dyn Error>> {
        let (settings, application) = self.assemble()?;
        settings.run(application)
    }
}

pub struct Pages<R, F> {
    initial: R,
    provide: F,
    cache_limit: usize,
}

impl Desktop {
    /// Create one typed state provider and navigation stack per window.
    pub fn pages<R: Route, F: FnOnce(&Scope) -> R::State>(
        initial: R,
        provide: F,
    ) -> WindowBuilder<Pages<R, F>> {
        WindowBuilder::configure(Pages {
            initial,
            provide,
            cache_limit: 3,
        })
    }
}

impl<R: Route, F: FnOnce(&Scope) -> R::State> WindowBuilder<Pages<R, F>> {
    /// Maximum number of inactive widget trees. Eviction keeps page state.
    pub fn page_cache_limit(mut self, count: usize) -> Self {
        self.app.cache_limit = count;
        self
    }
    fn assemble(mut self) -> Result<(Settings, ReactiveApplication<Router<R>>), TextError> {
        let style = (
            self.settings.theme.clone(),
            self.settings.fonts()?,
            self.settings.limits,
        );
        let Pages {
            initial,
            provide,
            cache_limit,
        } = self.app;
        let app = ReactiveApplication::new(|scope, events| {
            Router::new(initial, provide(scope), scope, events, style, cache_limit)
        });
        Ok((self.settings, app))
    }

    pub fn host(self) -> Result<impl DesktopHost<ReactiveApplication<Router<R>>>, Box<dyn Error>> {
        let (settings, application) = self.assemble()?;
        Ok(settings.desktop.host(application)?)
    }
    pub fn run(self) -> Result<(), Box<dyn Error>> {
        let (settings, application) = self.assemble()?;
        settings.run(application)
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
