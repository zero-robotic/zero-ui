//! Typed control composition for message-driven views.
use std::panic::Location;
use zui_core::api::{
    action::{ActionEvent, ActionId, ActionView, EditField, FieldEditor, ValueView, WidgetAction},
    view::{Key, View},
};
use zui_desktop::app::{ViewContext, messages::MessageBuilder};
use zui_widgets::theme::{Theme, TypeRole};
use zui_widgets::{ButtonActivated, ButtonView, TextView};

/// Typed routes for a view owned by an existing ViewApplication. Use one
/// instance per independently rebuilt view. Each description replaces that
/// instance's route set on commit in ViewApplication::view_committed.
pub struct MessageRoutes<M>(zui_desktop::app::messages::MessageRoutes<M>);

impl<M> Default for MessageRoutes<M> {
    fn default() -> Self {
        Self(Default::default())
    }
}

impl<M> MessageRoutes<M> {
    pub fn view(
        &self,
        theme: &Theme,
        families: &[String],
        describe: impl FnOnce(&Ui<'_, M>) -> View,
    ) -> View {
        self.0.build(|routes| {
            describe(&Ui {
                theme,
                families,
                routes,
            })
        })
    }

    pub fn commit(&mut self) {
        self.0.commit();
    }

    /// Retire the current routes when the owning view is unmounted.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn resolve(&self, event: &ActionEvent, tree: &ViewContext<'_>) -> Option<M> {
        self.0.resolve(event, tree)
    }
}

pub struct Ui<'a, M> {
    theme: &'a Theme,
    families: &'a [String],
    routes: &'a MessageBuilder<'a, M>,
}

impl<'a, M: 'static> Ui<'a, M> {
    pub fn theme(&self) -> &Theme {
        self.theme
    }

    /// Override the theme for a subtree while sharing its action routes.
    pub fn with_theme<R>(&self, theme: &Theme, describe: impl FnOnce(&Ui<'_, M>) -> R) -> R {
        describe(&Ui {
            theme,
            families: self.families,
            routes: self.routes,
        })
    }

    pub fn font_families(&self) -> &[String] {
        self.families
    }

    pub fn heading(&self, text: impl Into<String>) -> View {
        self.label(text, TypeRole::Heading)
    }

    pub fn text(&self, text: impl Into<String>) -> View {
        self.label(text, TypeRole::Body)
    }

    pub fn label(&self, text: impl Into<String>, role: TypeRole) -> View {
        View::new(TextView::themed(
            self.theme,
            text,
            self.families.to_vec(),
            role,
        ))
    }

    #[track_caller]
    pub fn button(&self, label: impl Into<String>, message: M) -> View
    where
        M: Clone,
    {
        self.route(
            |action| {
                View::new(ButtonView::themed(
                    self.theme,
                    label,
                    self.families.to_vec(),
                    action,
                ))
            },
            move |_: &ButtonActivated| Some(message.clone()),
        )
    }

    #[track_caller]
    pub fn control<C: ActionView, B: FnOnce(ActionId) -> C>(&self, build: B) -> Control<'_, M, B> {
        Control {
            routes: self.routes,
            build,
            key: None,
            site: Location::caller(),
        }
    }

    /// Adapt an existing composite whose generated children share an action ID.
    #[track_caller]
    pub fn route<E: 'static>(
        &self,
        build: impl FnOnce(ActionId) -> View,
        map: impl Fn(&E) -> Option<M> + 'static,
    ) -> View {
        self.routes.attach(Location::caller(), None, build, map)
    }

    /// Deliver several payload types emitted under the same composite action ID.
    #[track_caller]
    pub fn route_actions(
        &self,
        build: impl FnOnce(ActionId) -> View,
        actions: ActionRoutes<M>,
    ) -> View {
        self.routes
            .attach_action(Location::caller(), None, build, move |action| {
                actions.0.iter().find_map(|map| map(action))
            })
    }

    /// Render a child page using its own message type.
    #[track_caller]
    pub fn map<Child: 'static, R>(
        &self,
        message: impl Fn(Child) -> M + Clone + 'static,
        describe: impl FnOnce(&Ui<'_, Child>) -> R,
    ) -> R {
        self.routes.map(message, |routes| {
            describe(&Ui {
                routes,
                theme: self.theme,
                families: self.families,
            })
        })
    }

    /// Describe one model field once and share it among independently routed editors.
    pub fn field<T, F: Fn(T) -> M + Clone + 'static>(
        &self,
        value: T,
        on_edit: F,
    ) -> MessageField<'_, T, M, F> {
        MessageField {
            ui: self,
            value,
            on_edit,
        }
    }

    /// Distinguish repeated view descriptions by stable business identity.
    /// Keep the corresponding view keyed as usual when children can reorder.
    pub fn scoped<R>(&self, key: impl Into<Key>, describe: impl FnOnce(&Ui<'_, M>) -> R) -> R {
        self.routes.scoped(key.into(), |routes| {
            describe(&Ui {
                routes,
                theme: self.theme,
                families: self.families,
            })
        })
    }
}

type ActionMapper<M> = Box<dyn Fn(&WidgetAction) -> Option<M>>;

/// Map a composite control's distinct payload types in registration order.
pub struct ActionRoutes<M>(Vec<ActionMapper<M>>);

impl<M> Default for ActionRoutes<M> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<M: 'static> ActionRoutes<M> {
    pub fn on<E: 'static>(self, map: impl Fn(&E) -> M + 'static) -> Self {
        self.filter_map(move |event| Some(map(event)))
    }

    /// Register a payload type that can also be ignored for specific events.
    pub fn filter_map<E: 'static>(mut self, map: impl Fn(&E) -> Option<M> + 'static) -> Self {
        self.0
            .push(Box::new(move |action| action.payload::<E>().and_then(&map)));
        self
    }
}

pub struct Control<'a, M, B> {
    routes: &'a MessageBuilder<'a, M>,
    build: B,
    key: Option<Key>,
    site: &'static Location<'static>,
}

impl<M: 'static, C: ActionView, B: FnOnce(ActionId) -> C> Control<'_, M, B> {
    /// Give both the action route and View a stable identity.
    pub fn keyed(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn on(self, map: impl Fn(&C::Action) -> M + 'static) -> View {
        self.filter_map(move |action| Some(map(action)))
    }

    pub fn filter_map(self, map: impl Fn(&C::Action) -> Option<M> + 'static) -> View {
        self.routes.attach(
            self.site,
            self.key,
            |id| {
                let mut spec = (self.build)(id);
                spec.set_action(id);
                spec.into_view()
            },
            map,
        )
    }
}

impl<M: 'static, C: ValueView, B: FnOnce(ActionId) -> C> Control<'_, M, B> {
    /// Map only value changes. The view's value is still supplied by the model.
    pub fn on_value(self, map: impl Fn(C::Value) -> M + 'static) -> View {
        self.filter_map(move |action| C::requested_value(action).map(&map))
    }
}

/// A snapshot and its typed edit message, valid for this view description.
pub struct MessageField<'a, T, M, F> {
    ui: &'a Ui<'a, M>,
    value: T,
    on_edit: F,
}

impl<T: Clone + 'static, M: 'static, F: Fn(T) -> M + Clone + 'static> MessageField<'_, T, M, F> {
    /// Bind a composite view whose event uses a control-specific representation.
    #[track_caller]
    pub fn route<E: 'static>(
        &self,
        build: impl FnOnce(T, ActionId) -> View,
        requested: impl Fn(&E) -> T + 'static,
    ) -> View {
        let on_edit = self.on_edit.clone();
        self.ui.route(
            |id| build(self.value.clone(), id),
            move |event| Some(on_edit(requested(event))),
        )
    }

    /// A button requesting a new value based on the displayed field snapshot.
    #[track_caller]
    pub fn button(&self, label: impl Into<String>, change: impl Fn(T) -> T + 'static) -> View {
        let value = self.value.clone();
        let on_edit = self.on_edit.clone();
        self.ui
            .control(|id| ButtonView::themed(self.ui.theme, label, self.ui.families.to_vec(), id))
            .on(move |_| on_edit(change(value.clone())))
    }
}

impl<T: Clone + PartialEq + 'static, M: 'static, F: Fn(T) -> M + Clone + 'static> EditField
    for MessageField<'_, T, M, F>
{
    type Value = T;

    fn value(&self) -> T {
        self.value.clone()
    }

    #[track_caller]
    fn try_editor<C: FieldEditor<Value = T>>(
        &self,
        build: impl FnOnce(T, ActionId) -> C,
    ) -> Result<View, C::Error> {
        let on_edit = self.on_edit.clone();
        self.ui.routes.try_attach_action(
            Location::caller(),
            None,
            |action| C::describe(self.value.clone(), action, build),
            move |action| {
                action
                    .payload::<C::Change>()
                    .and_then(C::value_from)
                    .map(&on_edit)
            },
        )
    }
}
