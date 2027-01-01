use crate::app::{ViewAction, ViewContext};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    marker::PhantomData,
    rc::{Rc, Weak},
};
use zui_core::api::{
    action::{ActionEvent, ActionId, ActionView},
    view::View,
};
use zui_core::state::{Disposal, Scope, ScopeToken};
use zui_render::types::Rect;

/// Stable typed route. The final clone dropping disconnects its handler;
/// disposing its scope disconnects it even if stale handles remain elsewhere.
pub struct Event<T> {
    pub(super) connection: Connection,
    marker: PhantomData<fn(T)>,
}

#[derive(Clone)]
pub(super) struct Connection {
    pub(super) id: ActionId,
    _subscription: Rc<Subscription>,
}
struct Subscription {
    disconnect: Rc<dyn Fn()>,
    _disposal: Disposal,
}
impl Drop for Subscription {
    fn drop(&mut self) {
        (self.disconnect)();
    }
}
impl<T> Clone for Event<T> {
    fn clone(&self) -> Self {
        Self {
            connection: self.connection.clone(),
            marker: PhantomData,
        }
    }
}
impl<T> Event<T> {
    pub fn id(&self) -> ActionId {
        self.connection.id
    }
    /// Build a spec whose primary action payload matches this route.
    pub fn view<V: ActionView<Action = T>>(&self, build: impl FnOnce(ActionId) -> V) -> View {
        let mut spec = build(self.id());
        spec.set_action(self.id());
        spec.into_view()
    }
}

type Handler<M> = dyn Fn(&mut M, &ActionEvent, Option<&ViewContext<'_>>) -> Option<ViewAction>;
type Callback<M> = dyn Fn(&mut M, u64);
struct Pending<M>(Box<Callback<M>>);
struct Registry<M> {
    pending: RefCell<VecDeque<Weak<Pending<M>>>>,
    epoch: Cell<u64>,
    next: Cell<u64>,
    handlers: RefCell<BTreeMap<ActionId, Rc<Handler<M>>>>,
}
/// Application-local event registration, reusable for dynamically created
/// components. Dispatch never holds a registry borrow while calling business code.
pub struct Events<M> {
    tasks: super::Tasks<M>,
    registry: Rc<Registry<M>>,
    scope: ScopeToken,
    active: Option<Rc<dyn Fn() -> bool>>,
}
impl<M> Clone for Events<M> {
    fn clone(&self) -> Self {
        Self {
            tasks: self.tasks.clone(),
            registry: self.registry.clone(),
            scope: self.scope.clone(),
            active: self.active.clone(),
        }
    }
}
impl<M: 'static> Events<M> {
    pub(super) fn new(scope: &Scope, tasks: super::Tasks<M>) -> Self {
        Self {
            tasks,
            registry: Rc::new(Registry {
                next: Cell::new(0),
                pending: Default::default(),
                epoch: Default::default(),
                handlers: RefCell::new(BTreeMap::new()),
            }),
            scope: scope.token(),
            active: None,
        }
    }
    pub fn tasks(&self) -> &super::Tasks<M> {
        &self.tasks
    }
    /// Share routing while tying new registrations to a child component's scope.
    pub fn scoped(&self, scope: &Scope) -> Self {
        Self {
            scope: scope.token(),
            tasks: self.tasks.scoped(scope),
            ..self.clone()
        }
    }
    /// Temporarily suppress input to a mounted component without destroying its subscriptions.
    pub fn when_active(&self, active: impl Fn() -> bool + 'static) -> Self {
        let parent = self.active.clone();
        Self {
            active: Some(Rc::new(move || {
                parent.as_ref().is_none_or(|f| f()) && active()
            })),
            ..self.clone()
        }
    }
    /// Diagnostic count, useful for detecting accidental per-build registration.
    pub fn subscription_count(&self) -> usize {
        self.registry.handlers.borrow().len()
    }
    pub fn on<T: 'static>(&self, handler: impl Fn(&mut M, &T) -> ViewAction + 'static) -> Event<T> {
        self.register(move |model, payload, _, _| handler(model, payload))
    }
    pub fn scope(&self) -> &ScopeToken {
        &self.scope
    }
    /// Resolve the trigger's committed bounds on demand, before mutating the model.
    pub fn on_at<T: 'static>(
        &self,
        handler: impl Fn(&mut M, &T, Rect) -> ViewAction + 'static,
    ) -> Event<T> {
        self.register(move |model, payload, event, context| {
            if let Some(rect) = context.and_then(|tree| tree.presented_bounds(event.source).ok()) {
                handler(model, payload, rect)
            } else {
                ViewAction::default()
            }
        })
    }
    fn register<T: 'static>(
        &self,
        handler: impl Fn(&mut M, &T, &ActionEvent, Option<&ViewContext<'_>>) -> ViewAction + 'static,
    ) -> Event<T> {
        let number = self.registry.next.get();
        self.registry
            .next
            .set(number.checked_add(1).expect("event IDs exhausted"));
        let id = ActionId(number);
        if self.scope.is_alive() {
            let owner = self.scope.clone();
            let active = self.active.clone();
            self.registry.handlers.borrow_mut().insert(
                id,
                Rc::new(move |model, event, context| {
                    if !owner.is_alive() || active.as_ref().is_some_and(|f| !f()) {
                        return None;
                    }
                    event
                        .action
                        .payload::<T>()
                        .map(|payload| handler(model, payload, event, context))
                }),
            );
        }
        let weak = Rc::downgrade(&self.registry);
        let disconnect: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(registry) = weak.upgrade() {
                let removed = registry.handlers.borrow_mut().remove(&id);
                drop(removed);
            }
        });
        let cleanup = disconnect.clone();
        let disposal = self.scope.on_dispose(move || cleanup());
        Event {
            connection: Connection {
                id,
                _subscription: Rc::new(Subscription {
                    disconnect,
                    _disposal: disposal,
                }),
            },
            marker: PhantomData,
        }
    }
    /// Track a read independently of rendering. Only queue weak work while
    /// properties are notifying. A batch delivers the final distinct value.
    #[must_use = "retain the observer for as long as changes should be delivered"]
    pub fn watch<T: Clone + PartialEq + 'static>(
        &self,
        read: impl Fn() -> T + 'static,
        notify: impl Fn(&mut M, T) + 'static,
    ) -> impl Sized + 'static {
        let registry = Rc::downgrade(&self.registry);
        let owner = self.scope.clone();
        Rc::new_cyclic(|weak: &Weak<Pending<M>>| {
            let weak = weak.clone();
            let mut observer = zui_core::state::Observer::notifying(move || {
                if let Some(registry) = registry.upgrade() {
                    registry.pending.borrow_mut().push_back(weak.clone());
                }
            });
            let last = RefCell::new(observer.observe_isolated(&read));
            let observer = RefCell::new(observer);
            let delivered = Cell::new(0u64);
            Pending(Box::new(move |model: &mut M, epoch| {
                if !owner.is_alive() {
                    return;
                }
                let value = observer.borrow_mut().observe_isolated(&read);
                if *last.borrow() != value {
                    last.replace(value.clone());
                    // Re-arm even on feedback, but never recurse around a cycle.
                    if delivered.replace(epoch) != epoch {
                        notify(model, value)
                    }
                }
            }))
        })
    }
    pub(super) fn flush(&self, model: &mut M) {
        let queue = &self.registry.pending;
        if queue.borrow().is_empty() {
            return;
        }
        let epoch = self.registry.epoch.get().wrapping_add(1);
        self.registry.epoch.set(epoch);
        while let Some(job) = {
            let mut pending = queue.borrow_mut();
            pending.pop_front()
        } {
            if let Some(job) = job.upgrade() {
                (job.0)(model, epoch);
            }
        }
    }
    pub(super) fn dispatch(
        &self,
        model: &mut M,
        event: &ActionEvent,
        context: Option<&ViewContext<'_>>,
    ) -> ViewAction {
        let handler = self
            .registry
            .handlers
            .borrow()
            .get(&event.action.id)
            .cloned();
        handler
            .and_then(|handler| handler(model, event, context))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zui_core::api::action::WidgetAction;
    use zui_render::types::NodeId;
    fn action(id: ActionId, value: impl std::any::Any) -> ActionEvent {
        ActionEvent {
            source: NodeId(1),
            action: WidgetAction::new(id, value),
        }
    }
    #[test]
    fn hidden_scopes_ignore_stale_input_without_reconnecting() {
        let scope = Scope::new();
        let events = Events::<usize>::new(&scope, super::super::tasks::Mailbox::new(&scope).1);
        let visible = Rc::new(Cell::new(true));
        let gate = visible.clone();
        let nested = events.when_active(move || gate.get()).scoped(&scope);
        let route = nested.on(|count, _: &()| {
            *count += 1;
            ViewAction::default()
        });
        let mut count = 0;
        for shown in [true, false, false, true] {
            visible.set(shown);
            events.dispatch(&mut count, &action(route.id(), ()), None);
        }
        assert_eq!(count, 2);
        assert_eq!(events.subscription_count(), 1);
    }
    #[test]
    fn cloned_handlers_disconnect_on_last_drop_or_scope_disposal() {
        let root = Scope::new();
        let events = Events::<usize>::new(&root, super::super::tasks::Mailbox::new(&root).1);
        let child = Scope::new();
        let scoped = events.scoped(&child);
        let captured = Rc::new(());
        let weak = Rc::downgrade(&captured);
        let route = scoped.on(move |model, value: &usize| {
            let _ = &captured;
            *model += value;
            ViewAction::default()
        });
        let clone = route.clone();
        let id = route.id();
        drop(route);
        let mut model = 0;
        events.dispatch(&mut model, &action(id, 2_usize), None);
        assert_eq!(model, 2);
        events.dispatch(&mut model, &action(id, "wrong payload"), None);
        assert_eq!(model, 2);
        drop(child);
        assert_eq!(events.subscription_count(), 0);
        assert!(weak.upgrade().is_none());
        events.dispatch(&mut model, &action(id, 10_usize), None);
        assert_eq!(model, 2);
        drop(clone);
        let next = events.on(|_, _: &usize| ViewAction::default());
        assert_ne!(id, next.id());
        drop(next);
        assert_eq!(events.subscription_count(), 0);
    }
    #[test]
    fn removing_a_handler_can_drop_another_subscription_without_borrow_conflicts() {
        let scope = Scope::new();
        let events = Events::<()>::new(&scope, super::super::tasks::Mailbox::new(&scope).1);
        let nested = events.on(|_, _: &()| ViewAction::default());
        let outer = events.on(move |_, _: &()| {
            let _ = &nested;
            ViewAction::default()
        });
        assert_eq!(events.subscription_count(), 2);
        drop(outer);
        assert_eq!(events.subscription_count(), 0);
    }
    #[test]
    fn repeated_registration_and_disposal_do_not_accumulate_handlers() {
        let scope = Scope::new();
        let events = Events::<()>::new(&scope, super::super::tasks::Mailbox::new(&scope).1);
        for _ in 0..1000 {
            let route = events.on(|_, _: &()| ViewAction::default());
            assert_eq!(events.subscription_count(), 1);
            drop(route);
        }
        assert_eq!(events.subscription_count(), 0);
    }
}
