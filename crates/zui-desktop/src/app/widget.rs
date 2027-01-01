//! Declarative application assembly, independent of concrete controls and services.
use crate::app::{
    Application, ApplicationError, RefreshMetrics, RefreshPhase, ViewContext, refresh::Profiler,
    view_context,
};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
    time::Duration,
};
use zui_core::api::{
    action::ActionEvent, layout::LayoutEngine, text::TextService, view::View, widget::Invalidation,
};
use zui_core::tree::{Tree, TreeError, TreeLimits};
use zui_render::paint::Scene;
use zui_render::platform::{
    ImeRequest, ImeSessionId, InputEvent, NativeWindow, WindowAction, WindowEvent, WindowMetrics,
};
use zui_render::renderer::{Frame, FrameDamage};
use zui_render::types::{Color, NodeId};

/// One-shot application intent resolved against the current committed tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewFocusRequest {
    Focus(NodeId),
    Clear,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ViewAction {
    pub window: WindowAction,
    /// State affecting the View changed. Multiple updates coalesce before drawing.
    pub rebuild: bool,
}
impl ViewAction {
    pub fn rebuild() -> Self {
        Self {
            window: WindowAction::redraw(),
            rebuild: true,
        }
    }
    pub fn exit() -> Self {
        Self {
            window: WindowAction::exit(),
            rebuild: false,
        }
    }
}

/// Description chosen at the coalesced rebuild boundary. Applications may select
/// independently affected subtrees, or a complete root description.
pub enum ViewUpdate {
    Root(View),
    Subtree { root: NodeId, view: View },
    Subtrees(Vec<(NodeId, View)>),
}

/// Identity of one mount. A dormant tree belongs to its owner and cannot
/// outlive it. The host only retains a weak reference to the current slot.
pub struct TreeSlot {
    parked: Rc<RefCell<Option<Tree>>>,
    retain: bool,
}
impl TreeSlot {
    pub fn new(retain: bool) -> Self {
        Self {
            parked: Rc::default(),
            retain,
        }
    }
    /// Retire the slot itself. A host still showing this page during a batch
    /// of navigation events must not park its tree after the eviction.
    pub fn evict(&mut self) {
        self.parked = Rc::default();
    }
    pub fn is_cached(&self) -> bool {
        self.parked.borrow().is_some()
    }
}

/// Application-owned state and typed messages. Only unhandled window input is
/// offered to `update`; control actions are mapped after propagation finishes.
pub trait ViewApplication {
    /// Configuration applied on each window connection.
    fn render_limits(&self) -> zui_render::renderer::RenderLimits {
        Default::default()
    }

    fn tree_slot(&self) -> Option<&TreeSlot> {
        None
    }
    type Message;
    fn view(&self) -> View;
    /// Deliver pending model changes before taking a view snapshot, including
    /// frames requested directly without an intervening input event.
    fn flush_changes(&mut self) {}
    /// Called after the initial tree is built and after successful reconciliation.
    fn view_committed(&mut self) {}
    /// Observable adapters report pending changes without manual rebuild flags.
    fn view_is_dirty(&self) -> bool {
        false
    }
    /// Invoked after propagation. Default preserves the existing message API.
    fn action(&mut self, event: &ActionEvent, tree: &ViewContext<'_>) -> ViewAction {
        if let Some(message) = self.map_action_with_tree(event, tree) {
            self.message(message)
        } else {
            ViewAction::default()
        }
    }
    /// Resolve scope against the current tree after all pending model updates.
    /// Include every changed property; choose Root if scope is uncertain. The
    /// default preserves existing behavior. Missing/stale subtree IDs are errors.
    fn view_update(&self, _tree: &ViewContext<'_>) -> ViewUpdate {
        ViewUpdate::Root(self.view())
    }
    /// Called after reconciliation and successful layout, before input/drawing.
    /// Resolve pending intent using current keys/IDs and consume it when returning
    /// Some. None leaves focus unchanged. This may run multiple times per frame;
    /// do not change View-affecting model state here. Missing virtual rows may be
    /// retried by retaining intent, but this hook does not schedule another frame.
    /// An invalid request fails preparation; consumed intent is not restored.
    fn take_focus_request(&mut self, _tree: &ViewContext<'_>) -> Option<ViewFocusRequest> {
        None
    }
    fn map_action(&self, _action: &ActionEvent) -> Option<Self::Message> {
        None
    }
    /// Read committed source geometry when mapping actions (e.g. overlay anchors).
    /// The tree stays read-only; controls and core never know the application.
    fn map_action_with_tree(
        &self,
        action: &ActionEvent,
        _tree: &ViewContext<'_>,
    ) -> Option<Self::Message> {
        self.map_action(action)
    }
    fn message(&mut self, _message: Self::Message) -> ViewAction {
        ViewAction::default()
    }
    fn update(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> ViewAction;
    fn connected(&mut self, _window: &dyn NativeWindow) {}
    fn disconnected(&mut self) {}
    fn background(&self) -> Color {
        Color::BLACK
    }
}

/// Owns the model, persistent tree, and injected layout/text services. Concrete
/// service construction and font registration belong to the caller.
pub struct WidgetHost<M, L, T> {
    profiler: Profiler,
    model: M,
    tree: Tree,
    slot: Option<(Weak<RefCell<Option<Tree>>>, bool)>,
    limits: TreeLimits,
    session_epoch: u64,
    layout: L,
    text: T,
    rebuild: bool,
    retry_root: bool,
    ime: Option<ImeRequest>,
    clipboard: Box<dyn zui_core::api::clipboard::Clipboard>,
    next_frame: Option<Duration>,
}
impl<M: ViewApplication, L: LayoutEngine, T: TextService> WidgetHost<M, L, T> {
    pub fn new(mut model: M, layout: L, text: T, limits: TreeLimits) -> Result<Self, TreeError> {
        model.flush_changes();
        let tree = Tree::from_view(model.view(), limits)?;
        model.view_committed();
        Ok(Self {
            profiler: Profiler::default(),
            slot: model
                .tree_slot()
                .map(|s| (Rc::downgrade(&s.parked), s.retain)),
            limits,
            session_epoch: 0,
            model,
            tree,
            layout,
            text,
            rebuild: false,
            retry_root: false,
            ime: None,
            clipboard: Box::new(zui_core::api::clipboard::UnavailableClipboard),
            next_frame: None,
        })
    }
    pub fn with_clipboard(
        mut self,
        clipboard: impl zui_core::api::clipboard::Clipboard + 'static,
    ) -> Self {
        self.clipboard = Box::new(clipboard);
        self
    }
    /// Profiling is opt-in; disabling it avoids reading the wall clock.
    pub fn set_profiling(&mut self, enabled: bool) {
        self.profiler.enabled = enabled;
    }
    pub fn refresh_metrics(&self) -> &RefreshMetrics {
        &self.profiler.metrics
    }
    pub fn take_refresh_metrics(&mut self) -> RefreshMetrics {
        std::mem::take(&mut self.profiler.metrics)
    }
    pub fn model(&self) -> &M {
        &self.model
    }
    /// Read-only runtime inspection for diagnostics; mutation remains coordinated.
    pub fn tree(&self) -> &Tree {
        &self.tree
    }
    pub fn view_context(&self) -> ViewContext<'_> {
        view_context(&self.tree)
    }
    fn commit_root(&mut self, view: View) -> Result<(), TreeError> {
        let next = self.model.tree_slot();
        let same = match (&self.slot, next) {
            (None, None) => true,
            (Some((old, _)), Some(new)) => std::ptr::eq(old.as_ptr(), Rc::as_ptr(&new.parked)),
            _ => false,
        };
        if same {
            return self.tree.reconcile(view).map(|_| ());
        }
        // Only park the active tree after the destination validates successfully.
        let replacement = if let Some(mut cached) = next.and_then(|s| s.parked.take()) {
            if let Err(error) = cached.reconcile(view) {
                next.unwrap().parked.replace(Some(cached));
                return Err(error);
            }
            cached
        } else {
            Tree::from_view(view, self.limits)?
        };
        let mut old = std::mem::replace(&mut self.tree, replacement);
        if let Some((slot, true)) = self.slot.take()
            && let Some(slot) = slot.upgrade()
        {
            old.suspend_input();
            old.invalidate(Invalidation::Paint);
            slot.replace(Some(old));
        }
        self.slot = next.map(|s| (Rc::downgrade(&s.parked), s.retain));
        self.ime = None;
        self.session_epoch = self.session_epoch.wrapping_add(1);
        self.next_frame = None;
        Ok(())
    }
    fn prepare(&mut self, metrics: WindowMetrics) -> Result<(), TreeError> {
        self.model.flush_changes();
        self.rebuild |= self.model.view_is_dirty();
        if self.rebuild {
            let started = self.profiler.start();
            // Observing a region consumes its dirty state while building the view.
            // If validation failed, retry from authoritative model state.
            let update = if self.retry_root {
                ViewUpdate::Root(self.model.view())
            } else {
                self.model.view_update(&self.view_context())
            };
            self.profiler.finish(RefreshPhase::View, started);
            let started = self.profiler.start();
            let result = match update {
                ViewUpdate::Subtrees(updates) => self.tree.reconcile_subtrees(updates).map(|_| ()),
                ViewUpdate::Root(view) => self.commit_root(view),
                ViewUpdate::Subtree { root, view } => {
                    self.tree.reconcile_subtree(root, view).map(|_| ())
                }
            };
            self.profiler.finish(RefreshPhase::Reconcile, started);
            if let Err(error) = result {
                self.retry_root = true;
                self.ime = None;
                self.next_frame = None;
                return Err(error);
            }
            self.retry_root = false;
            self.model.view_committed();
            self.rebuild = false;
        }
        let result = (|| {
            self.prepare_layout(metrics)?;
            if let Some(request) = self.model.take_focus_request(&view_context(&self.tree)) {
                self.tree.request_focus(match request {
                    ViewFocusRequest::Focus(id) => Some(id),
                    ViewFocusRequest::Clear => None,
                })?;
                // Focus notifications may change geometry. Finish that work before
                // input dispatch or IME queries without asking for another intent.
                if self.tree.invalidation() == Invalidation::Layout {
                    self.prepare_layout(metrics)?;
                }
            }
            Ok(())
        })();
        if result.is_err() {
            self.ime = None;
            self.next_frame = None;
        }
        result
    }
    fn prepare_layout(&mut self, metrics: WindowMetrics) -> Result<(), TreeError> {
        let started = self.profiler.start();
        let result =
            self.tree
                .layout_with_text(&mut self.layout, &mut self.text, metrics.logical_size());
        self.profiler.finish(RefreshPhase::Layout, started);
        if result? && self.profiler.enabled {
            self.profiler.metrics.layouts += 1;
        }
        Ok(())
    }
    fn advance(
        &mut self,
        drawable: bool,
        elapsed: Duration,
        action: &mut WindowAction,
    ) -> Result<(), TreeError> {
        if !drawable {
            self.next_frame = None;
            return Ok(());
        }
        // A pending reconciliation may change or remove timer owners. Leave
        // the deadline intact until we can advance the committed tree.
        if self.rebuild || action.exit {
            return Ok(());
        }
        let started = self.profiler.start();
        let mut actions = Vec::new();
        let result = self
            .tree
            .advance_animations_with_actions(elapsed, &mut actions);
        self.profiler.finish(RefreshPhase::Animation, started);
        match result {
            Ok(update) => self.next_frame = update.next_frame,
            Err(error) => {
                self.next_frame = None;
                return Err(error);
            }
        }
        self.dispatch_actions(actions, action);
        Ok(())
    }
    fn dispatch_actions(&mut self, events: Vec<ActionEvent>, action: &mut WindowAction) {
        for event in events {
            let response = self.model.action(&event, &view_context(&self.tree));
            self.apply(response, action);
        }
    }
    #[inline]
    fn render_scene(
        &mut self,
        scene: &mut Scene,
        metrics: WindowMetrics,
        frame_time: Option<Duration>,
        previous: Option<Frame>,
    ) -> Result<(WindowAction, FrameDamage), TreeError> {
        let mut action = WindowAction::default();
        if !metrics.drawable() {
            self.ime = None;
            self.next_frame = None;
            return Ok((action, FrameDamage::Full));
        }
        self.prepare(metrics)?;
        if let Some(elapsed) = frame_time {
            self.advance(true, elapsed, &mut action)?;
            if action.exit {
                return Ok((action, FrameDamage::Full));
            }
            // The redraw request from a rebuild also lets the next frame
            // discover timers mounted after this advance.
            if self.rebuild || self.tree.invalidation() == Invalidation::Layout {
                self.prepare(metrics)?;
            }
        }
        self.refresh_ime(true)?;
        // Publish only after reconciliation, layout and preparation succeed.
        let started = self.profiler.start();
        let frame = Frame {
            extent: metrics.extent,
            scale: metrics.scale,
            background: self.model.background(),
        };
        let result = self.tree.scene_update(frame, previous);
        self.profiler.finish(RefreshPhase::Scene, started);
        let (next, damage) = result?;
        *scene = next;
        Ok((action, damage))
    }
    fn refresh_ime(&mut self, drawable: bool) -> Result<(), TreeError> {
        if !drawable
            || self
                .ime
                .is_some_and(|r| self.tree.focused().map(|id| id.0) != Some(r.session.owner))
        {
            self.ime = None;
        }
        // Keep the previous committed area while a new frame is pending. Never
        // force model reconciliation merely to query IME geometry.
        if drawable && !self.rebuild && self.tree.invalidation() != Invalidation::Layout {
            self.ime = self.tree.text_input()?.map(|target| ImeRequest {
                session: ImeSessionId {
                    owner: target.id.0,
                    generation: target.generation.wrapping_add(self.session_epoch),
                },
                cursor_area: target.cursor_area,
            });
        }
        Ok(())
    }
    fn apply(&mut self, response: ViewAction, action: &mut WindowAction) {
        let changed = response.rebuild || self.model.view_is_dirty();
        if self.profiler.enabled && changed {
            self.profiler.metrics.rebuild_requests += 1;
            self.profiler.metrics.coalesced_rebuilds += u64::from(self.rebuild);
        }
        self.rebuild |= changed;
        action.merge(response.window);
        action.redraw |= changed;
    }
    fn flush_wakes(
        &mut self,
        metrics: WindowMetrics,
        elapsed: Duration,
        action: &mut WindowAction,
    ) -> Result<(), TreeError> {
        let drawable = metrics.drawable();
        self.advance(drawable, elapsed, action)?;
        action.redraw |= self.rebuild || self.tree.invalidation() != Invalidation::None;
        self.refresh_ime(drawable)
    }
}
impl<M: ViewApplication, L: LayoutEngine, T: TextService> Application for WidgetHost<M, L, T> {
    fn render_limits(&self) -> zui_render::renderer::RenderLimits {
        self.model.render_limits()
    }

    fn profiling_enabled(&self) -> bool {
        self.profiler.enabled
    }
    fn record_presentation(&mut self, duration: Duration) {
        if self.profiler.enabled {
            self.profiler
                .metrics
                .record(RefreshPhase::Present, duration);
        }
    }
    /// Consecutive Wake events share one animation/IME flush. Input, focus and
    /// lifecycle events are barriers and retain the ordinary update semantics.
    fn update_batch(
        &mut self,
        events: impl IntoIterator<Item = WindowEvent>,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<WindowAction, ApplicationError> {
        let mut merged = WindowAction::default();
        let mut pending = false;
        for event in events {
            if event == WindowEvent::Wake {
                let response = self.model.update(event, metrics, elapsed);
                self.apply(response, &mut merged);
                pending = true;
            } else {
                if pending {
                    self.flush_wakes(metrics, elapsed, &mut merged)?;
                    pending = false;
                    if merged.exit {
                        break;
                    }
                }
                let window = self.update(event, metrics, elapsed)?;
                self.apply(
                    ViewAction {
                        window,
                        rebuild: false,
                    },
                    &mut merged,
                );
            }
            if merged.exit {
                break;
            }
        }
        if pending {
            self.flush_wakes(metrics, elapsed, &mut merged)?;
        }
        Ok(merged)
    }
    fn animation_deadline(&self) -> Option<Duration> {
        self.next_frame
    }
    fn animate(
        &mut self,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<bool, ApplicationError> {
        Ok(self.animate_action(metrics, elapsed)?.redraw)
    }
    fn animate_action(
        &mut self,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<WindowAction, ApplicationError> {
        let drawable = metrics.drawable();
        if drawable {
            self.prepare(metrics)?;
        }
        let mut action = WindowAction::default();
        self.advance(drawable, elapsed, &mut action)?;
        self.refresh_ime(drawable)?;
        action.redraw |=
            drawable && (self.rebuild || self.tree.invalidation() != Invalidation::None);
        Ok(action)
    }
    fn connected(&mut self, window: &dyn NativeWindow) {
        self.ime = None;
        self.next_frame = None;
        self.model.connected(window);
        self.rebuild = true;
    }
    fn update(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> Result<WindowAction, ApplicationError> {
        let drawable = metrics.drawable();
        let metrics_changed = matches!(
            event,
            WindowEvent::Resumed | WindowEvent::Resized | WindowEvent::ScaleChanged
        );
        let mut action = WindowAction::default();
        if matches!(
            event,
            WindowEvent::Focused(false) | WindowEvent::Occluded(true)
        ) {
            self.tree.cancel_input();
            self.ime = None;
        }
        let mut handled = false;
        if let WindowEvent::Input(input) = &event {
            if !drawable {
                self.tree.cancel_input();
                self.ime = None;
                self.next_frame = None;
                return Ok(action);
            }
            // Preserve touch as an unhandled application event until the core's
            // multi-contact path is implemented; do not emulate a mouse pointer.
            if !matches!(input, InputEvent::Touch { .. }) {
                self.prepare(metrics)?;
                // Reconciliation may replace the editor or reset its text before
                // this queued native event arrives. Do not deliver composition data
                // until the new session has been published to the window driver.
                let obsolete_ime = if matches!(
                    input,
                    InputEvent::ImePreedit { .. } | InputEvent::ImeCommit(_)
                ) {
                    let target = self.tree.text_input()?;
                    !target.is_some_and(|target| {
                        self.ime.is_some_and(|request| {
                            request.session.owner == target.id.0
                                && request.session.generation
                                    == target.generation.wrapping_add(self.session_epoch)
                        })
                    })
                } else {
                    false
                };
                if obsolete_ime {
                    handled = true;
                } else {
                    let started = self.profiler.start();
                    let result = self.tree.dispatch_input_with_services(
                        input.clone(),
                        &mut zui_core::api::event::EventServices {
                            clipboard: self.clipboard.as_mut(),
                        },
                    );
                    self.profiler.finish(RefreshPhase::Input, started);
                    let result = result?;
                    handled = result.handled;
                    action.redraw |= result.invalidation != Invalidation::None;
                    self.dispatch_actions(result.actions, &mut action);
                }
            }
        }
        if !handled {
            let response = self.model.update(event, metrics, elapsed);
            self.apply(response, &mut action);
        }
        self.advance(drawable, elapsed, &mut action)?;
        self.rebuild |= self.model.view_is_dirty();
        action.redraw |=
            self.rebuild || metrics_changed || self.tree.invalidation() != Invalidation::None;
        self.refresh_ime(drawable)?;
        Ok(action)
    }
    fn draw(
        &mut self,
        scene: &mut Scene,
        metrics: WindowMetrics,
        _: Duration,
    ) -> Result<(), ApplicationError> {
        self.render_scene(scene, metrics, None, None)?;
        Ok(())
    }
    fn draw_frame(
        &mut self,
        scene: &mut Scene,
        metrics: WindowMetrics,
        elapsed: Duration,
        previous: Option<Frame>,
    ) -> Result<(WindowAction, FrameDamage), ApplicationError> {
        Ok(self.render_scene(scene, metrics, Some(elapsed), previous)?)
    }
    fn background(&self) -> Color {
        self.model.background()
    }
    fn ime_request(&self) -> Option<ImeRequest> {
        self.ime
    }
    fn disconnected(&mut self) {
        self.ime = None;
        self.next_frame = None;
        self.tree.cancel_input();
        self.model.disconnected();
        self.rebuild = true;
    }
}
