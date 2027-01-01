//! Live fields own their subscriptions independently of view/region rebuilds.
use super::{Event, Events, FormField, events::Connection};
use crate::app::ViewAction;
use std::{any::TypeId, cell::RefCell, collections::BTreeMap};
use zui_core::api::{
    action::{ActionId, EditField, FieldEditor},
    view::View,
};
use zui_core::state::{Property, WriteError};

/// Observable value owned by a component or a form draft.
pub trait FieldSource: Clone + 'static {
    type Value: Clone + PartialEq + 'static;
    fn read(&self) -> Self::Value;
    fn write(&self, value: Self::Value) -> Result<bool, WriteError>;
}

impl<V: Clone + PartialEq + 'static> FieldSource for Property<V> {
    type Value = V;
    fn read(&self) -> V {
        self.get()
    }
    fn write(&self, value: V) -> Result<bool, WriteError> {
        self.set(value)
    }
}

impl<T: 'static, V: Clone + PartialEq + 'static> FieldSource for FormField<T, V> {
    type Value = V;
    fn read(&self) -> V {
        self.get()
    }
    fn write(&self, value: V) -> Result<bool, WriteError> {
        self.set(value)
    }
}

/// Create once per field. Editors of the same type share an action route;
/// distinct types may interpret the same action payload differently.
pub struct ReactiveField<M, S> {
    source: S,
    events: Events<M>,
    routes: RefCell<BTreeMap<TypeId, Connection>>,
}

impl<M: 'static> Events<M> {
    pub(super) fn field_event<C, S>(&self, source: &S) -> Event<C::Change>
    where
        C: FieldEditor,
        S: FieldSource<Value = C::Value>,
    {
        let target = source.clone();
        self.on(move |_, change| {
            if let Some(value) = C::value_from(change) {
                let _ = target.write(value);
            }
            ViewAction::default()
        })
    }

    pub fn field<S: FieldSource>(&self, source: &S) -> ReactiveField<M, S> {
        ReactiveField {
            source: source.clone(),
            events: self.clone(),
            routes: RefCell::new(BTreeMap::new()),
        }
    }
}

impl<M: 'static, S: FieldSource> EditField for ReactiveField<M, S> {
    type Value = S::Value;

    fn value(&self) -> S::Value {
        self.source.read()
    }

    fn try_editor<C: FieldEditor<Value = S::Value>>(
        &self,
        build: impl FnOnce(S::Value, ActionId) -> C,
    ) -> Result<View, C::Error> {
        let id = self.route::<C>();
        C::describe(self.source.read(), id, build)
    }
}

impl<M: 'static, S: FieldSource> ReactiveField<M, S> {
    fn route<C: FieldEditor<Value = S::Value>>(&self) -> ActionId {
        let mut routes = self.routes.borrow_mut();
        routes
            .entry(TypeId::of::<C>())
            .or_insert_with(|| self.events.field_event::<C, _>(&self.source).connection)
            .id
    }
}
