use crate::app::ViewAction;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    marker::PhantomData,
    rc::Rc,
};
use zui_core::api::{
    action::{ActionEvent, ActionId, ActionView, FieldEditor, ValueView},
    view::View,
};
use zui_core::state::{Disposal, Property, Scope, ScopeToken};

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

/// One control kind connected to a shared property, which is authoritative both
/// initially and on subsequent refreshes. Create bindings outside view builds.
pub struct Binding<V: ValueView> {
    property: Property<V::Value>,
    event: Event<V::Action>,
}
impl<V: ValueView> Clone for Binding<V> {
    fn clone(&self) -> Self {
        Self {
            property: self.property.clone(),
            event: self.event.clone(),
        }
    }
}
impl<V: ValueView> Binding<V> {
    pub fn view(&self, build: impl FnOnce(V::Value, ActionId) -> V) -> View {
        V::describe(self.property.get(), self.event.id(), build).expect("infallible value view")
    }
}

type Handler<M> = dyn Fn(&mut M, &ActionEvent) -> Option<ViewAction>;
struct Registry<M> {
    next: Cell<u64>,
    handlers: RefCell<BTreeMap<ActionId, Rc<Handler<M>>>>,
}
/// Application-local event registration, reusable for dynamically created
/// components. Dispatch never holds a registry borrow while calling business code.
pub struct Events<M> {
    registry: Rc<Registry<M>>,
    scope: ScopeToken,
    active: Option<Rc<dyn Fn() -> bool>>,
}
impl<M> Clone for Events<M> {
    fn clone(&self) -> Self {
        Self {
            registry: self.registry.clone(),
            scope: self.scope.clone(),
            active: self.active.clone(),
        }
    }
}
impl<M: 'static> Events<M> {
    pub(super) fn new(scope: &Scope) -> Self {
        Self {
            registry: Rc::new(Registry {
                next: Cell::new(0),
                handlers: RefCell::new(BTreeMap::new()),
            }),
            scope: scope.token(),
            active: None,
        }
    }
    /// Share routing while tying new registrations to a child component's scope.
    pub fn scoped(&self, scope: &Scope) -> Self {
        Self {
            scope: scope.token(),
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
    pub fn binding<V: ValueView>(&self, property: &Property<V::Value>) -> Binding<V> {
        Binding {
            property: property.clone(),
            event: self.field_event::<V, _>(property),
        }
    }
    pub fn on<T: 'static>(&self, handler: impl Fn(&mut M, &T) -> ViewAction + 'static) -> Event<T> {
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
                Rc::new(move |model, event| {
                    if !owner.is_alive() || active.as_ref().is_some_and(|f| !f()) {
                        return None;
                    }
                    event
                        .action
                        .payload::<T>()
                        .map(|payload| handler(model, payload))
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
    pub fn bind<T: 'static, V: Clone + PartialEq + 'static>(
        &self,
        property: &Property<V>,
        value: impl Fn(&T) -> V + 'static,
    ) -> Event<T> {
        let property = property.clone();
        self.on(move |_, payload| {
            // A property may belong to a shorter-lived scope than its route.
            // A late request to that property is intentionally ignored.
            let _ = property.set(value(payload));
            ViewAction::default()
        })
    }
    pub(super) fn dispatch(&self, model: &mut M, event: &ActionEvent) -> ViewAction {
        let handler = self
            .registry
            .handlers
            .borrow()
            .get(&event.action.id)
            .cloned();
        handler
            .and_then(|handler| handler(model, event))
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
        let events = Events::<usize>::new(&scope);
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
            events.dispatch(&mut count, &action(route.id(), ()));
        }
        assert_eq!(count, 2);
        assert_eq!(events.subscription_count(), 1);
    }
    #[test]
    fn cloned_handlers_disconnect_on_last_drop_or_scope_disposal() {
        let root = Scope::new();
        let events = Events::<usize>::new(&root);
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
        events.dispatch(&mut model, &action(id, 2_usize));
        assert_eq!(model, 2);
        events.dispatch(&mut model, &action(id, "wrong payload"));
        assert_eq!(model, 2);
        drop(child);
        assert_eq!(events.subscription_count(), 0);
        assert!(weak.upgrade().is_none());
        events.dispatch(&mut model, &action(id, 10_usize));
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
        let events = Events::<()>::new(&scope);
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
        let events = Events::<()>::new(&scope);
        for _ in 0..1000 {
            let route = events.on(|_, _: &()| ViewAction::default());
            assert_eq!(events.subscription_count(), 1);
            drop(route);
        }
        assert_eq!(events.subscription_count(), 0);
    }
}
