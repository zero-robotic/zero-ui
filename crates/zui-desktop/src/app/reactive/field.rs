//! Live fields own their subscriptions independently of view/region rebuilds.
use super::{Emitter, Events, FormField, events::Connection};
use crate::app::ViewAction;
use std::{
    any::{Any, TypeId},
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
};
use zui_core::api::{
    action::{ActionId, EditField, FieldEditor},
    view::View,
};
use zui_core::state::{Property, WriteError};

/// Observable value owned by a component or a form draft.
pub trait FieldSource: 'static {
    type Value: Clone + PartialEq + 'static;
    fn read(&self) -> Self::Value;
    /// An editor with a local draft can omit per-keystroke rendering dependencies.
    /// Change listeners still observe the tracked read above.
    fn editor_value(&self) -> Self::Value {
        self.read()
    }
    /// Changes when an editor must discard its local draft, even for equal values.
    fn reset_revision(&self) -> u64 {
        0
    }
    fn write(&self, value: Self::Value) -> Result<bool, WriteError>;
}

impl<T: Clone + PartialEq + 'static> FieldSource for Rc<dyn FieldSource<Value = T>> {
    type Value = T;
    fn read(&self) -> T {
        self.as_ref().read()
    }
    fn editor_value(&self) -> T {
        self.as_ref().editor_value()
    }
    fn write(&self, value: T) -> Result<bool, WriteError> {
        self.as_ref().write(value)
    }
    fn reset_revision(&self) -> u64 {
        self.as_ref().reset_revision()
    }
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
    fn reset_revision(&self) -> u64 {
        FormField::reset_revision(self)
    }
    fn read(&self) -> V {
        self.get()
    }
    fn write(&self, value: V) -> Result<bool, WriteError> {
        self.set(value)
    }
}

type Secondary<M> = Rc<dyn Fn(&mut M, &dyn Any)>;

struct Inner<M, S: FieldSource> {
    source: S,
    events: Events<M>,
    routes: RefCell<BTreeMap<TypeId, Connection>>,
    edited: Option<Emitter<M, S::Value>>,
    secondary: RefCell<Option<Secondary<M>>>,
}

/// One field owns one stable route per editor type, shared by all its views.
pub struct ReactiveField<M, S: FieldSource>(Rc<Inner<M, S>>);

impl<M, S: FieldSource> Clone for ReactiveField<M, S> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<M: 'static> Events<M> {
    pub fn field<S: Clone + FieldSource>(&self, source: &S) -> ReactiveField<M, S> {
        self.editor(source, None)
    }
    pub fn editor<S: Clone + FieldSource>(
        &self,
        source: &S,
        edited: Option<Emitter<M, S::Value>>,
    ) -> ReactiveField<M, S> {
        ReactiveField(Rc::new(Inner {
            source: source.clone(),
            events: self.clone(),
            routes: Default::default(),
            edited,
            secondary: Default::default(),
        }))
    }
}

impl<M: 'static, S: FieldSource> ReactiveField<M, S> {
    pub fn events(&self) -> &Events<M> {
        &self.0.events
    }
    /// Apply a typed composite control edit with the same write/change semantics.
    pub fn edit(&self, model: &mut M, value: S::Value) {
        self.0.apply(model, value)
    }
    pub fn source(&self) -> &S {
        &self.0.source
    }

    /// Handle non-value actions, such as submission, on the same route.
    pub fn on_secondary<T: 'static>(&self, handler: impl Fn(&mut M, &T) + 'static) {
        self.0.secondary.replace(Some(Rc::new(move |model, action| {
            if let Some(event) = action.downcast_ref::<T>() {
                handler(model, event);
            }
        })));
    }

    fn route<C: FieldEditor<Value = S::Value>>(&self) -> ActionId {
        let inner = &self.0;
        let register = || {
            let weak = Rc::downgrade(inner);
            inner
                .events
                .on(move |model, change: &C::Change| {
                    let Some(field) = weak.upgrade() else {
                        return ViewAction::default();
                    };
                    if let Some(value) = C::value_from(change) {
                        field.apply(model, value);
                    } else {
                        let handler = field.secondary.borrow().clone();
                        if let Some(handler) = handler {
                            handler(model, change);
                        }
                    }
                    ViewAction::default()
                })
                .connection
        };
        inner
            .routes
            .borrow_mut()
            .entry(TypeId::of::<C>())
            .or_insert_with(register)
            .id
    }
}

impl<M: 'static, S: FieldSource> Inner<M, S> {
    fn apply(&self, model: &mut M, value: S::Value) {
        if let Ok(true) = self.source.write(value)
            && let Some(edited) = self.edited.as_ref()
        {
            edited.emit(model, self.source.read());
        }
    }
}

impl<M: 'static, S: FieldSource> EditField for ReactiveField<M, S> {
    type Value = S::Value;
    fn value(&self) -> S::Value {
        self.source().editor_value()
    }
    fn try_editor<C: FieldEditor<Value = S::Value>>(
        &self,
        build: impl FnOnce(S::Value, ActionId) -> C,
    ) -> Result<View, C::Error> {
        C::describe(self.value(), self.route::<C>(), build)
    }
}
