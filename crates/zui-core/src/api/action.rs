//! Opaque control actions interpreted only by the application assembly layer.
use alloc::boxed::Box;
use core::{any::Any, fmt};
use zui_render::types::NodeId;

/// Chosen by the application while constructing a control description.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionId(pub u64);

pub struct WidgetAction {
    pub id: ActionId,
    payload: Box<dyn Any>,
}
impl WidgetAction {
    pub fn new(id: ActionId, payload: impl Any) -> Self {
        Self {
            id,
            payload: Box::new(payload),
        }
    }
    /// The caller knows the control's public payload contract. The core only
    /// transports this value and never recognizes application or control types.
    pub fn payload<T: Any>(&self) -> Option<&T> {
        self.payload.downcast_ref()
    }
}
impl fmt::Debug for WidgetAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WidgetAction")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}
#[derive(Debug)]
pub struct ActionEvent {
    pub source: NodeId,
    pub action: WidgetAction,
}

/// Primary typed action exposed by a declarative control. Assembly adapters can
/// connect a handler without knowing the concrete widget or erasing its payload.
/// Controls may additionally emit diagnostic or secondary action payloads.
pub trait ActionView: Sized + 'static {
    type Action: 'static;
    fn set_action(&mut self, action: ActionId);
    /// Convert either a leaf spec or a composite control into a description.
    fn into_view(self) -> crate::api::view::View;
}

/// A controlled value and the primary action requesting its replacement.
/// This describes the control contract, not state ownership or subscriptions.
pub trait ValueView: ActionView {
    type Value: Clone + PartialEq + 'static;
    fn set_value(&mut self, value: Self::Value);
    /// None for secondary actions such as submission or rejection.
    fn requested_value(action: &Self::Action) -> Option<Self::Value>;
}

/// Contract used to connect a controlled editor to any field with the same
/// value type. Composite editors can report validation errors during construction.
pub trait FieldEditor: Sized + 'static {
    type Value: Clone + PartialEq + 'static;
    type Error;
    type Change: 'static;
    fn build_for(
        self,
        value: Self::Value,
        action: ActionId,
    ) -> Result<crate::api::view::View, Self::Error>;
    fn value_from(change: &Self::Change) -> Option<Self::Value>;

    /// The source owns the final value even if a builder customized its spec.
    fn describe(
        value: Self::Value,
        action: ActionId,
        build: impl FnOnce(Self::Value, ActionId) -> Self,
    ) -> Result<crate::api::view::View, Self::Error> {
        build(value.clone(), action).build_for(value, action)
    }
}

impl<C: ValueView> FieldEditor for C {
    type Value = C::Value;
    type Error = core::convert::Infallible;
    type Change = C::Action;

    fn build_for(
        mut self,
        value: C::Value,
        action: ActionId,
    ) -> Result<crate::api::view::View, Self::Error> {
        self.set_value(value);
        self.set_action(action);
        Ok(self.into_view())
    }

    fn value_from(change: &C::Action) -> Option<C::Value> {
        C::requested_value(change)
    }
}

/// A field as seen by view code. An editor group can accept this contract
/// regardless of whether edits become messages, property writes or form edits.
pub trait EditField {
    type Value: Clone + PartialEq + 'static;

    /// Read the current field for labels and other read-only views.
    fn value(&self) -> Self::Value;

    #[track_caller]
    fn editor<C: FieldEditor<Value = Self::Value, Error = core::convert::Infallible>>(
        &self,
        build: impl FnOnce(Self::Value, ActionId) -> C,
    ) -> crate::api::view::View {
        self.try_editor(build).expect("infallible field editor")
    }

    #[track_caller]
    fn try_editor<C: FieldEditor<Value = Self::Value>>(
        &self,
        build: impl FnOnce(Self::Value, ActionId) -> C,
    ) -> Result<crate::api::view::View, C::Error>;
}
