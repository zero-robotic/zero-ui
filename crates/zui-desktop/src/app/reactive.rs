//! Optional state-driven application adapter. Core and controls only see the
//! existing View and opaque action contracts.
mod events;
mod signal;
pub use signal::{Connection, Emitter, Signal};
mod field;
pub use field::{FieldSource, ReactiveField};
mod form;
mod tasks;
pub use tasks::{Command, CommandError, PostError, TaskSender, Tasks};
mod region;
use crate::app::{ViewAction, ViewApplication, ViewContext, ViewUpdate};
pub use events::{Event, Events};
pub use form::{FormErrors, FormField, FormSession, FormStatus, FormSubmission};
pub use region::{Region, RegionChanges};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};
use zui_core::api::{action::ActionEvent, view::View};
use zui_core::state::{Observer, Scope};
use zui_render::platform::{NativeWindow, WindowEvent, WindowMetrics};
use zui_render::types::Color;

/// A component creates its state once, and describes its UI from that state.
pub trait Component: Sized + 'static {
    fn tree_slot(&self) -> Option<&super::TreeSlot> {
        None
    }
    /// Configuration applied on each window connection.
    fn render_limits(&self) -> zui_render::renderer::RenderLimits {
        Default::default()
    }

    fn view(&self) -> View;
    fn update(&mut self, event: WindowEvent, _: WindowMetrics, _: Duration) -> ViewAction {
        if event == WindowEvent::CloseRequested {
            ViewAction::exit()
        } else {
            ViewAction::default()
        }
    }
    fn connected(&mut self, _window: &dyn NativeWindow) {}
    fn disconnected(&mut self) {}
    fn background(&self) -> Color {
        Color::BLACK
    }
}

/// Opt-in refresh explanation; collecting diagnostics allocates, normal dirty
/// checks do not build this report.
#[derive(Clone, Debug)]
pub struct RefreshDiagnostics {
    pub root: Vec<zui_core::state::StateChange>,
    pub regions: Vec<RegionChanges>,
    pub forced_root: bool,
    pub subscriptions: usize,
}

/// Observes root and region dependencies for the widget host.
/// State changes are detected automatically; explicit rebuild remains available
/// for ordinary business fields that are not observable properties.
pub struct ReactiveApplication<M> {
    model: M,
    events: Events<M>,
    mailbox: tasks::Mailbox<M>,
    observer: RefCell<Observer>,
    _scope: Scope,
    force_root: Cell<bool>,
    queue: Rc<region::Queue>,
    regions: RefCell<Vec<Weak<region::RegionInner>>>,
}
impl<M: Component> ReactiveApplication<M> {
    pub fn new(create: impl FnOnce(&Scope, &mut Events<M>) -> M) -> Self {
        Self::with_tasks(|scope, events, _tasks| create(scope, events))
    }
    pub fn with_tasks(create: impl FnOnce(&Scope, &mut Events<M>, Tasks<M>) -> M) -> Self {
        let scope = Scope::new();
        let (mailbox, tasks) = tasks::Mailbox::new(&scope);
        let mut events = Events::new(&scope, tasks.clone());
        let model = create(&scope, &mut events, tasks);
        Self {
            model,
            events,
            mailbox,
            observer: RefCell::new(Observer::new()),
            _scope: scope,
            force_root: Cell::new(false),
            queue: Rc::default(),
            regions: RefCell::new(Vec::new()),
        }
    }
    pub fn pending_refresh(&self) -> RefreshDiagnostics {
        let mut regions = Vec::new();
        region::changes(&self.regions.borrow(), &mut regions);
        RefreshDiagnostics {
            root: self.observer.borrow().changes(),
            regions,
            forced_root: self.force_root.get(),
            subscriptions: self.events.subscription_count(),
        }
    }
    pub fn component(&self) -> &M {
        &self.model
    }
}
impl<M: Component> ViewApplication for ReactiveApplication<M> {
    fn render_limits(&self) -> zui_render::renderer::RenderLimits {
        self.model.render_limits()
    }

    fn tree_slot(&self) -> Option<&super::TreeSlot> {
        self.model.tree_slot()
    }
    type Message = ();
    fn view(&self) -> View {
        self.queue.clear();
        region::detach(&self.regions.borrow());
        let (view, regions) =
            region::collect(|| self.observer.borrow_mut().observe(|| self.model.view()));
        region::attach(&regions, &self.queue, Weak::new());
        *self.regions.borrow_mut() = regions;
        self.force_root.set(false);
        view
    }
    fn flush_changes(&mut self) {
        self.events.flush(&mut self.model);
    }
    fn view_is_dirty(&self) -> bool {
        self.observer.borrow().is_dirty() || self.queue.pending()
    }
    fn view_update(&self, tree: &ViewContext<'_>) -> ViewUpdate {
        if !self.force_root.get() && !self.observer.borrow().is_dirty() {
            let dirty = self.queue.drain();
            // Resolve every marker before rendering mutates observer subscriptions.
            if !dirty.is_empty()
                && let Some(targets) = region::locate(tree.tree, &dirty)
            {
                let mut updates = region::refresh(&self.queue, targets, dirty);
                if updates.len() == 1 {
                    let (root, view) = updates.pop().expect("single region");
                    return ViewUpdate::Subtree { root, view };
                }
                return ViewUpdate::Subtrees(updates);
            }
        }
        ViewUpdate::Root(self.view())
    }
    fn action(&mut self, event: &ActionEvent, tree: &ViewContext<'_>) -> ViewAction {
        let response = self.events.dispatch(&mut self.model, event, Some(tree));
        self.events.flush(&mut self.model);
        self.force_root
            .set(self.force_root.get() || response.rebuild);
        response
    }
    fn update(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> ViewAction {
        let mut response = self.mailbox.drain(&mut self.model);
        if !response.window.exit {
            tasks::merge(&mut response, self.model.update(event, metrics, elapsed));
        }
        self.events.flush(&mut self.model);
        self.force_root
            .set(self.force_root.get() || response.rebuild);
        response
    }
    fn connected(&mut self, window: &dyn NativeWindow) {
        self.mailbox.connect(window.event_waker());
        self.model.connected(window);
        self.events.flush(&mut self.model);
        self.force_root.set(true);
    }
    fn disconnected(&mut self) {
        self.mailbox.disconnect();
        self.model.disconnected();
    }
    fn background(&self) -> Color {
        self.model.background()
    }
}
