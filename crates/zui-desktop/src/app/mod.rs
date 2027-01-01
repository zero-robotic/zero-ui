//! Top-level platform and renderer assembly.
mod context;
pub use context::{ViewContext, view_context};
#[cfg(feature = "clipboard")]
pub mod clipboard;
mod ime;
pub mod messages;
mod refresh;
pub use refresh::{PhaseTiming, RefreshMetrics, RefreshPhase};
pub mod reactive;
#[cfg(test)]
mod tests;
mod wake;
mod widget;
pub use widget::{TreeSlot, ViewAction, ViewApplication, ViewFocusRequest, ViewUpdate, WidgetHost};
pub use zui_core::tree::{TreeError, TreeLimits};

pub type ApplicationError = Box<dyn std::error::Error + Send + Sync>;

use std::{sync::Arc, time::Duration};
use zui_render::paint::Scene;
use zui_render::platform::{
    ImeRequest, NativeWindow, PlatformError, RunReport, WindowAction, WindowConfig, WindowEvent,
    WindowHandler, WindowMetrics,
};
use zui_render::renderer::{Frame, FrameDamage};
use zui_render::renderer::{Presentation, Presenter, RendererFactory};
use zui_render::types::Color;

/// Scene-level contract for window drivers and offscreen rendering.
/// Declarative apps normally implement [ViewApplication] or [reactive::Component].
///
/// A driver calls [Self::draw_frame] for redraws and [Self::animate_action]
/// for animation wakes. Both return window requests for the driver to apply.
/// Use [Self::draw] for scene-only rendering.
pub trait Application {
    /// Configuration applied on each window connection.
    fn render_limits(&self) -> zui_render::renderer::RenderLimits {
        Default::default()
    }

    fn profiling_enabled(&self) -> bool {
        false
    }
    /// CPU wall time for renderer + presentation submission; not GPU completion time.
    fn record_presentation(&mut self, _duration: Duration) {}
    /// Process every event in order. Implementations may merge deferred work, never input events.
    fn update_batch(
        &mut self,
        events: impl IntoIterator<Item = WindowEvent>,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<WindowAction, ApplicationError>
    where
        Self: Sized,
    {
        let mut merged = WindowAction::default();
        for event in events {
            merged.merge(self.update(event, metrics, elapsed)?);
            if merged.exit {
                break;
            }
        }
        Ok(merged)
    }

    fn animation_deadline(&self) -> Option<Duration> {
        None
    }
    /// Redraw-only animation hook, used by the default implementation of
    /// [Self::animate_action]. Drivers use the full-action entry point.
    fn animate(
        &mut self,
        _metrics: WindowMetrics,
        _elapsed: Duration,
    ) -> Result<bool, ApplicationError> {
        Ok(false)
    }
    fn ime_request(&self) -> Option<ImeRequest> {
        None
    }
    /// Handles an animation wake and returns its window requests. Application
    /// timers continue to arrive through [Self::update].
    fn animate_action(
        &mut self,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<WindowAction, ApplicationError> {
        Ok(WindowAction {
            redraw: self.animate(metrics, elapsed)?,
            ..Default::default()
        })
    }
    fn connected(&mut self, _window: &dyn NativeWindow) {}
    fn update(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<WindowAction, ApplicationError>;
    /// Builds a scene. Drivers should use `draw_frame` to receive window actions
    /// produced while preparing a frame.
    fn draw(
        &mut self,
        scene: &mut Scene,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<(), ApplicationError>;
    /// Builds a frame and returns any window actions generated during preparation.
    /// A redraw in the result requests another frame. If exit is requested, the
    /// driver skips presentation. A previous frame authorizes a regional
    /// submission only for an unchanged target and background.
    fn draw_frame(
        &mut self,
        scene: &mut Scene,
        metrics: WindowMetrics,
        elapsed: Duration,
        _previous: Option<Frame>,
    ) -> Result<(WindowAction, FrameDamage), ApplicationError> {
        self.draw(scene, metrics, elapsed)?;
        Ok((WindowAction::default(), FrameDamage::Full))
    }
    fn background(&self) -> Color {
        Color::BLACK
    }
    fn disconnected(&mut self) {}
}

/// Run with an injected renderer, recreating its presenter on each connection.
pub fn run(
    config: WindowConfig,
    renderer: &dyn RendererFactory,
    application: impl Application,
) -> Result<RunReport, PlatformError> {
    crate::window::run(config, Driver::new(application, renderer))
}

struct Driver<'a, A> {
    application: A,
    renderer: &'a dyn RendererFactory,
    window: Option<Arc<dyn NativeWindow>>,
    presenter: Option<Box<dyn Presenter>>,
    scene: Scene,
    previous: Option<Frame>,
    wake: wake::WakeSchedule,
    ime: ime::ImeSync,
    input_available: bool,
}

impl<'a, A: Application> Driver<'a, A> {
    fn new(application: A, renderer: &'a dyn RendererFactory) -> Self {
        Self {
            application,
            renderer,
            window: None,
            presenter: None,
            scene: Scene::new(),
            previous: None,
            wake: wake::WakeSchedule::default(),
            ime: ime::ImeSync::default(),
            input_available: true,
        }
    }

    fn sync_animation(&mut self, available: bool) {
        self.wake.animation_at(
            available
                .then(|| self.application.animation_deadline())
                .flatten(),
        );
    }
    fn sync_ime(&mut self, available: bool) -> Result<(), PlatformError> {
        if let Some(window) = &self.window {
            let desired = if available && self.input_available {
                self.application.ime_request()
            } else {
                None
            };
            self.ime
                .sync(desired, |command| match command {
                    ime::Command::Enabled(enabled) => window.set_ime_enabled(enabled),
                    ime::Command::CursorArea(area) => window.set_ime_cursor_area(area),
                })
                .map_err(PlatformError::Handler)?;
        }
        Ok(())
    }
}

impl<A: Application> WindowHandler for Driver<'_, A> {
    fn connected(&mut self, window: Arc<dyn NativeWindow>) -> Result<(), PlatformError> {
        let presenter = self
            .renderer
            .create(window.clone(), self.application.render_limits())?;
        self.previous = None;
        self.presenter = Some(presenter);
        self.application.connected(window.as_ref());
        window.set_ime_enabled(false);
        self.ime = ime::ImeSync::default();
        self.input_available = true;
        self.window = Some(window);
        Ok(())
    }

    fn event(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<WindowAction, PlatformError> {
        if let WindowEvent::Focused(focused) = event {
            self.input_available = focused;
        }
        let drawable = metrics.drawable();
        if event == WindowEvent::RedrawRequested {
            if !drawable {
                self.previous = None;
                self.sync_ime(false)?;
                self.sync_animation(false);
                return Ok(WindowAction {
                    wake_at: self.wake.next(),
                    ..Default::default()
                });
            }
            self.scene.clear();
            let previous = self.previous.take().filter(|_| {
                self.presenter
                    .as_ref()
                    .is_some_and(|p| p.supports_updates(metrics.extent))
            });
            let (action, damage) =
                match self
                    .application
                    .draw_frame(&mut self.scene, metrics, elapsed, previous)
                {
                    Ok(action) => action,
                    Err(error) => {
                        self.sync_ime(false)?;
                        return Err(PlatformError::Handler(error));
                    }
                };
            if action.exit {
                self.sync_ime(false)?;
                self.sync_animation(false);
                return Ok(self.wake.application_action(action));
            }
            self.sync_ime(true)?;
            self.sync_animation(true);
            let frame = Frame {
                extent: metrics.extent,
                scale: metrics.scale,
                background: self.application.background(),
            };
            if let Some(window) = &self.window {
                window.pre_present_notify();
            }
            if let Some(presenter) = &mut self.presenter {
                let started = self
                    .application
                    .profiling_enabled()
                    .then(std::time::Instant::now);
                let presentation = match presenter.present(&self.scene, frame, &damage) {
                    Ok(presentation) => presentation,
                    Err(error) => {
                        self.sync_ime(false)?;
                        return Err(error.into());
                    }
                };
                if let Some(started) = started {
                    self.application.record_presentation(started.elapsed());
                }
                if presentation == Presentation::Presented {
                    self.previous = Some(frame);
                }
                match presentation {
                    Presentation::Presented | Presentation::Occluded => self.wake.presented(),
                    Presentation::Retry => {
                        self.wake.retry_at(elapsed + Duration::from_millis(16));
                    }
                }
            }
            return Ok(self.wake.application_action(action));
        }
        let (notify, retry, animation) = if event == WindowEvent::Wake {
            self.wake.take_due(elapsed)
        } else {
            (true, false, false)
        };
        let mut action = if notify {
            match self.application.update(event, metrics, elapsed) {
                Ok(action) => action,
                Err(error) => {
                    self.sync_ime(false)?;
                    return Err(PlatformError::Handler(error));
                }
            }
        } else {
            WindowAction::default()
        };
        action.redraw |= retry;
        if animation && drawable && !action.exit {
            match self.application.animate_action(metrics, elapsed) {
                Ok(animated) => action.merge(animated),
                Err(error) => {
                    self.sync_ime(false)?;
                    return Err(PlatformError::Handler(error));
                }
            }
        }
        let available = drawable && !action.exit;
        self.sync_ime(available)?;
        self.sync_animation(available);
        Ok(self.wake.application_action(action))
    }

    fn disconnected(&mut self) {
        // None is always valid, so this cannot fail validation.
        let _ = self.sync_ime(false);
        // Drop all display resources while the native handle is still alive.
        self.previous = None;
        self.presenter = None;
        self.window = None;
        self.wake = wake::WakeSchedule::default();
        self.ime = ime::ImeSync::default();
        self.application.disconnected();
    }
}
