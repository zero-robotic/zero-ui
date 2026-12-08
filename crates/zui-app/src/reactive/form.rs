//! Scoped form drafts and versioned submissions for reactive components.

use super::{Event, Events, Tasks};
use crate::ViewAction;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, sync::Arc};
use zui_api::{
    action::{ActionId, ValueView},
    view::View,
};
use zui_state::{Property, Scope, ScopeToken, WriteError};

/// Errors keyed by the same stable field names used by the form layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormErrors {
    pub message: Option<String>,
    pub fields: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FormStatus {
    #[default]
    Idle,
    Saving,
    Saved,
    Invalid(FormErrors),
    Failed(FormErrors),
}

impl FormStatus {
    pub fn errors(&self) -> Option<&FormErrors> {
        match self {
            Self::Invalid(errors) | Self::Failed(errors) => Some(errors),
            _ => None,
        }
    }
}

/// A typed snapshot and its completion token. Move it through a background
/// task and return it to the same session on the UI thread.
pub struct FormSubmission<T> {
    value: T,
    revision: u64,
    identity: Arc<()>,
}

impl<T> FormSubmission<T> {
    pub fn value(&self) -> &T {
        &self.value
    }
}

struct Draft<T> {
    value: RefCell<T>,
    scope: ScopeToken,
    revision: Property<u64>,
    reset: Property<u64>,
}

/// Optional edit session. The component owns this session alongside its
/// other UI state. The caller owns validation, persistence and record identity.
#[derive(Clone)]
pub struct FormSession<T> {
    draft: Rc<Draft<T>>,
    confirmed: Property<Rc<T>>,
    status: Property<(FormStatus, Option<u64>)>,
    pending: Rc<RefCell<Option<Arc<()>>>>,
}

impl<T: Clone + PartialEq + 'static> FormSession<T> {
    pub fn new(scope: &Scope, value: T) -> Self {
        Self {
            draft: Rc::new(Draft {
                value: RefCell::new(value.clone()),
                scope: scope.token(),
                revision: scope.property(0),
                reset: scope.property(0),
            }),
            confirmed: scope.property(Rc::new(value)),
            status: scope.property((FormStatus::Idle, None)),
            pending: Rc::new(RefCell::new(None)),
        }
    }

    /// Create a field once and share that handle among its editors and readers.
    /// The two projections must identify the same field of the draft.
    pub fn field<V>(&self, get: fn(&T) -> &V, get_mut: fn(&mut T) -> &mut V) -> FormField<T, V> {
        FormField {
            draft: self.draft.clone(),
            revision: self.draft.scope.property(0),
            get,
            get_mut,
        }
    }

    pub fn draft(&self) -> T {
        self.draft.revision.get();
        self.draft.value.borrow().clone()
    }

    pub fn confirmed(&self) -> Rc<T> {
        self.confirmed.get()
    }

    pub fn status(&self) -> FormStatus {
        let (status, error_revision) = self.status.get();
        if error_revision.is_some_and(|revision| revision != self.draft.revision.get()) {
            return FormStatus::Idle;
        }
        status
    }

    pub fn is_saving(&self) -> bool {
        self.status.get().0 == FormStatus::Saving
    }

    /// Opt in to live dirty tracking, e.g. for a Save button.
    pub fn is_dirty(&self) -> bool {
        self.draft.revision.get();
        *self.draft.value.borrow() != *self.confirmed.get()
    }

    /// Validate and capture the current draft. Returns None during a save or
    /// after validation fails. Validation runs on the UI thread and should
    /// only inspect the snapshot.
    pub fn begin(
        &self,
        validate: impl FnOnce(&T) -> Result<(), FormErrors>,
    ) -> Result<Option<FormSubmission<T>>, WriteError> {
        if self.pending.borrow().is_some() {
            return Ok(None);
        }
        let revision = self.draft.revision.get();
        let snapshot = self.draft();
        let validation = validate(&snapshot);
        if self.pending.borrow().is_some() || self.draft.revision.get() != revision {
            return Ok(None);
        }
        if let Err(errors) = validation {
            self.status
                .set((FormStatus::Invalid(errors), Some(revision)))?;
            return Ok(None);
        }
        self.status.set((FormStatus::Saving, None))?;
        let identity = Arc::new(());
        *self.pending.borrow_mut() = Some(identity.clone());
        Ok(Some(FormSubmission {
            value: snapshot,
            revision,
            identity,
        }))
    }

    /// Apply only this session's current submission. Success updates the
    /// confirmed baseline. Errors from an older draft are discarded.
    pub fn finish(
        &self,
        submission: FormSubmission<T>,
        result: Result<(), FormErrors>,
    ) -> Result<bool, WriteError> {
        self.finish_result(
            &submission.identity,
            submission.revision,
            result.map(|()| submission.value),
        )
    }

    /// Validate, start a blocking persistence worker, and deliver its result
    /// through the component's task queue. Keep Tasks scoped to the component
    /// that owns this session. The worker receives only the submitted snapshot.
    /// Returns whether a worker started; validation and launch failures are
    /// exposed through status.
    pub fn save<M: 'static>(
        &self,
        tasks: &Tasks<M>,
        session: fn(&M) -> &Self,
        validate: impl FnOnce(&T) -> Result<(), FormErrors>,
        persist: impl FnOnce(&T) -> Result<(), FormErrors> + Send + 'static,
    ) -> Result<bool, WriteError>
    where
        T: Send,
    {
        let Some(submission) = self.begin(validate)? else {
            return Ok(false);
        };
        let identity = submission.identity.clone();
        let revision = submission.revision;
        let sender = tasks.sender();
        let worker = std::thread::Builder::new()
            .name("zui-form-save".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    persist(submission.value())
                }))
                .unwrap_or_else(|_| {
                    Err(FormErrors {
                        message: Some("save worker panicked".into()),
                        ..Default::default()
                    })
                });
                sender.post_waiting(move |model| {
                    let _ = session(model).finish(submission, result);
                    ViewAction::default()
                })
            });
        match worker {
            Ok(_) => Ok(true),
            Err(error) => {
                self.finish_result(
                    &identity,
                    revision,
                    Err(FormErrors {
                        message: Some(error.to_string()),
                        ..Default::default()
                    }),
                )?;
                Ok(false)
            }
        }
    }

    fn finish_result(
        &self,
        identity: &Arc<()>,
        revision: u64,
        result: Result<T, FormErrors>,
    ) -> Result<bool, WriteError> {
        let mut pending = self.pending.borrow_mut();
        if !pending.as_ref().is_some_and(|id| Arc::ptr_eq(id, identity)) {
            return Ok(false);
        }
        match result {
            Ok(value) => {
                self.status.set((FormStatus::Saved, None))?;
                self.confirmed.set(Rc::new(value))?;
            }
            Err(errors) => {
                let status = if self.draft.revision.get() == revision {
                    (FormStatus::Failed(errors), Some(revision))
                } else {
                    (FormStatus::Idle, None)
                };
                self.status.set(status)?;
            }
        }
        *pending = None;
        Ok(true)
    }

    /// Restore the last confirmed values and reset editor-local drafts. An
    /// already submitted save may finish, without replacing the current draft.
    pub fn cancel(&self) -> Result<(), WriteError> {
        let value = self.confirmed.get();
        self.replace_draft((*value).clone())?;
        if self.pending.borrow().is_none() {
            self.status.set((FormStatus::Idle, None))?;
        }
        Ok(())
    }

    /// Switch records, invalidating any outstanding completion for the old one.
    pub fn reset(&self, value: T) -> Result<(), WriteError> {
        self.replace_draft(value.clone())?;
        self.confirmed.set(Rc::new(value))?;
        self.status.set((FormStatus::Idle, None))?;
        self.pending.borrow_mut().take();
        Ok(())
    }

    fn replace_draft(&self, value: T) -> Result<(), WriteError> {
        self.draft
            .revision
            .set(self.draft.revision.get().wrapping_add(1))?;
        self.draft
            .reset
            .set(self.draft.reset.get().wrapping_add(1))?;
        *self.draft.value.borrow_mut() = value;
        Ok(())
    }
}

/// A typed projection into a session's draft, reusable by multiple controls.
pub struct FormField<T, V> {
    draft: Rc<Draft<T>>,
    revision: Property<u64>,
    get: fn(&T) -> &V,
    get_mut: fn(&mut T) -> &mut V,
}

impl<T, V> Clone for FormField<T, V> {
    fn clone(&self) -> Self {
        Self {
            draft: self.draft.clone(),
            revision: self.revision.clone(),
            get: self.get,
            get_mut: self.get_mut,
        }
    }
}

impl<T: 'static, V: Clone + PartialEq + 'static> FormField<T, V> {
    pub fn get(&self) -> V {
        self.revision.get();
        self.draft.reset.get();
        self.snapshot()
    }

    pub fn set(&self, value: V) -> Result<bool, WriteError> {
        let changed = (self.get)(&self.draft.value.borrow()) != &value;
        self.revision
            .set(self.revision.get().wrapping_add(u64::from(changed)))?;
        if changed {
            self.draft
                .revision
                .set(self.draft.revision.get().wrapping_add(1))?;
            *(self.get_mut)(&mut self.draft.value.borrow_mut()) = value;
        }
        Ok(changed)
    }

    pub fn bind<C: ValueView<Value = V>, M: 'static>(
        &self,
        events: &Events<M>,
    ) -> FormBinding<T, C> {
        let target = self.clone();
        let event = events.on(move |_, action: &C::Action| {
            if let Some(value) = C::requested_value(action) {
                let _ = target.set(value);
            }
            ViewAction::default()
        });
        FormBinding {
            field: self.clone(),
            event,
        }
    }

    fn snapshot(&self) -> V {
        (self.get)(&self.draft.value.borrow()).clone()
    }
}

pub struct FormBinding<T, C: ValueView> {
    field: FormField<T, C::Value>,
    event: Event<C::Action>,
}

impl<T: 'static, C: ValueView> FormBinding<T, C> {
    /// Build a live control, observing the shared form draft.
    pub fn view(&self, build: impl FnOnce(C::Value, ActionId) -> C) -> View {
        self.event.view(|action| build(self.field.get(), action))
    }

    /// Build a live control from a preconfigured spec, replacing its value once.
    pub fn configured(&self, mut spec: C) -> View {
        spec.set_value(self.field.get());
        spec.set_action(self.event.id());
        spec.into_view()
    }

    /// For locally editable controls such as TextInputView. Editor changes are
    /// collected for submission without subscribing this view to each edit.
    /// Set the control's reset revision to the third argument, so Cancel and
    /// record switches replace the local editor even for equal text snapshots.
    pub fn local_view(&self, build: impl FnOnce(C::Value, ActionId, u64) -> C) -> View {
        self.event
            .view(|action| build(self.field.snapshot(), action, self.field.draft.reset.get()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_result_cannot_replace_draft_or_apply_errors_to_a_new_revision() {
        let scope = Scope::new();
        let form = FormSession::new(&scope, String::from("original"));
        let field = form.field(|text| text, |text| text);
        field.set("A".into()).unwrap();
        let first = form.begin(|_| Ok(())).unwrap().unwrap();
        assert!(form.begin(|_| Ok(())).unwrap().is_none());
        field.set("B".into()).unwrap();
        assert!(form.finish(first, Ok(())).unwrap());
        assert_eq!(&**form.confirmed(), "A");
        assert_eq!(form.draft(), "B");

        let second = form.begin(|_| Ok(())).unwrap().unwrap();
        field.set("C".into()).unwrap();
        field.set("B".into()).unwrap();
        assert!(form.finish(second, Err(FormErrors::default())).unwrap());
        assert_eq!(form.status(), FormStatus::Idle);

        let previous_record = form.begin(|_| Ok(())).unwrap().unwrap();
        form.reset("other".into()).unwrap();
        assert!(!form.finish(previous_record, Ok(())).unwrap());
        assert_eq!(&**form.confirmed(), "other");
        assert_eq!(form.draft(), "other");
    }

    #[test]
    fn snapshots_validate_and_cancel_recovers_the_last_confirmed_value() {
        let scope = Scope::new();
        let form = FormSession::new(&scope, String::from("confirmed"));
        let field = form.field(|text| text, |text| text);
        field.set(String::new()).unwrap();
        let errors = FormErrors {
            fields: [("name".into(), "Required".into())].into(),
            message: None,
        };
        assert!(form.begin(|_| Err(errors.clone())).unwrap().is_none());
        assert_eq!(form.status().errors(), Some(&errors));
        assert_eq!(&**form.confirmed(), "confirmed");
        field.set("new text".into()).unwrap();
        assert_eq!(form.status().errors(), None);
        form.cancel().unwrap();
        assert_eq!(field.get(), "confirmed");
        assert!(!form.is_dirty());
        assert_eq!(form.status(), FormStatus::Idle);
    }
}
