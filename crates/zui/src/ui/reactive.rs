//! Build once alongside component state. Each field owns its event routes
//! and observes only the values read while describing that control.
use super::Controls;
use crate::{
    api::{
        action::EditField,
        view::{Key, View},
    },
    app::{
        ViewAction,
        reactive::{Event, Events, FieldSource, ReactiveField, Region},
        state::{Property, Scope, WriteError},
    },
    theme::Theme,
    widgets::{ButtonActivated, ButtonView, NumericRange, TextInputEvent, column, row},
};
use std::rc::Rc;

#[derive(Clone)]
struct Style {
    theme: Rc<dyn Fn() -> Theme>,
    families: Rc<[String]>,
    disabled: Option<Rc<dyn Fn() -> bool>>,
    key: Option<Key>,
}

/// Construct during component initialization. Retain the returned regions in
/// the component and mount them with Region::view.
pub struct ReactiveUi<'a, M> {
    scope: &'a Scope,
    events: &'a Events<M>,
    style: Style,
}

impl<'a, M: 'static> ReactiveUi<'a, M> {
    pub fn new(scope: &'a Scope, events: &'a Events<M>, families: impl Into<Rc<[String]>>) -> Self {
        Self {
            scope,
            events,
            style: Style {
                theme: Rc::new(Theme::desktop_dark),
                families: families.into(),
                disabled: None,
                key: None,
            },
        }
    }
    pub fn scope(&self) -> &Scope {
        self.scope
    }
    pub fn with_theme(mut self, theme: impl Fn() -> Theme + 'static) -> Self {
        self.style.theme = Rc::new(theme);
        self
    }
    pub fn keyed(&self, key: impl Into<Key>) -> Self {
        Self {
            scope: self.scope,
            events: self.events,
            style: Style {
                key: Some(key.into()),
                ..self.style.clone()
            },
        }
    }
    /// Enable a group of editors from a shared checkbox or switch.
    pub fn enabled_by<S: FieldSource<Value = bool>>(&self, field: &Field<M, S>) -> Self {
        let source = field.source().clone();
        self.disabled_when(move || !source.read())
    }
    pub fn disabled_when(&self, condition: impl Fn() -> bool + 'static) -> Self {
        let mut style = self.style.clone();
        let parent = style.disabled.take();
        style.disabled = Some(Rc::new(move || {
            parent.as_ref().is_some_and(|f| f()) || condition()
        }));
        Self {
            scope: self.scope,
            events: self.events,
            style,
        }
    }

    /// A field local to this window, page or component.
    pub fn field<T: Clone + PartialEq + 'static>(&self, initial: T) -> Field<M, Property<T>> {
        self.bind(&self.scope.property(initial))
    }

    /// Use an existing property, form draft or custom source.
    pub fn bind<S: FieldSource>(&self, source: &S) -> Field<M, S> {
        Field {
            binding: self.events.field(source),
            style: self.style.clone(),
        }
    }

    pub fn view(&self, describe: impl Fn(&Controls<'_>) -> View + 'static) -> Region {
        self.style.region(describe)
    }
    pub fn text(&self, text: impl Fn() -> String + 'static) -> Region {
        self.view(move |ui| ui.text(text()))
    }
    pub fn heading(&self, label: impl Into<String>) -> Region {
        let label = label.into();
        self.view(move |ui| ui.heading(&label))
    }
    pub fn button(&self, label: impl Into<String>, on_click: impl Fn(&mut M) + 'static) -> Region {
        let label = label.into();
        self.button_with(move || label.clone(), on_click)
    }
    pub fn button_with(
        &self,
        label: impl Fn() -> String + 'static,
        on_click: impl Fn(&mut M) + 'static,
    ) -> Region {
        let click = self.events.on(move |model, _: &ButtonActivated| {
            on_click(model);
            ViewAction::default()
        });
        self.style.button(click, label)
    }

    /// Keep child subscriptions alive without subscribing the layout to child state.
    pub fn column(&self, children: impl IntoIterator<Item = Region>, gap: f64) -> Region {
        self.layout(children, move |items| column(items).gap_xy(0., gap).build())
    }
    pub fn row(&self, children: impl IntoIterator<Item = Region>, gap: f64) -> Region {
        self.layout(children, move |items| row(items).gap_xy(gap, 0.).build())
    }
    fn layout(
        &self,
        children: impl IntoIterator<Item = Region>,
        build: impl Fn(Vec<View>) -> View + 'static,
    ) -> Region {
        let children: Vec<_> = children.into_iter().collect();
        let key = self.style.key.clone();
        Region::new(move || {
            let mut view = build(children.iter().map(Region::view).collect());
            view.key = key.clone();
            view
        })
    }
}

impl Style {
    fn button(
        &self,
        click: Event<ButtonActivated>,
        label: impl Fn() -> String + 'static,
    ) -> Region {
        self.region(move |ui| {
            click.view(|id| {
                let mut spec =
                    ButtonView::themed(ui.theme(), label(), ui.font_families().to_vec(), id);
                spec.disabled = ui.disabled;
                spec
            })
        })
    }

    fn region(&self, describe: impl Fn(&Controls<'_>) -> View + 'static) -> Region {
        let style = self.clone();
        Region::new(move || {
            let theme = (style.theme)();
            let ui = Controls::new(&theme, &style.families)
                .disabled(style.disabled.as_ref().is_some_and(|f| f()));
            let mut view = describe(&ui);
            if let Some(key) = &style.key {
                view.key = Some(key.clone());
            }
            view
        })
    }
}

/// Shared value, change handling and control descriptions for a single field.
/// Clone to capture a handle in a callback. Clones share the same event routes.
pub struct Field<M, S: FieldSource> {
    binding: ReactiveField<M, S>,
    style: Style,
}
impl<M, S: FieldSource> Clone for Field<M, S> {
    fn clone(&self) -> Self {
        Self {
            binding: self.binding.clone(),
            style: self.style.clone(),
        }
    }
}
impl<M: 'static, S: FieldSource> Field<M, S> {
    pub fn get(&self) -> S::Value {
        self.binding.value()
    }
    /// Programmatic writes refresh readers without invoking the editor callback.
    pub fn set(&self, value: S::Value) -> Result<bool, WriteError> {
        self.binding.source().write(value)
    }
    pub fn source(&self) -> &S {
        self.binding.source()
    }
    pub fn on_change(self, handler: impl Fn(&mut M, S::Value) + 'static) -> Self {
        self.binding.on_change(handler);
        self
    }
    pub fn keyed(&self, key: impl Into<Key>) -> Self {
        let mut field = self.clone();
        field.style.key = Some(key.into());
        field
    }
    pub fn display(&self, format: impl Fn(S::Value) -> String + 'static) -> Region {
        let source = self.source().clone();
        let mut style = self.style.clone();
        style.disabled = None;
        style.region(move |ui| ui.text(format(source.read())))
    }
    /// Request a change from the latest value, using the same change hook as editors.
    pub fn button(
        &self,
        label: impl Into<String>,
        change: impl Fn(S::Value) -> S::Value + 'static,
    ) -> Region {
        let label = label.into();
        let click = self.binding.action(move |value, _| change(value));
        self.style.button(click, move || label.clone())
    }
    /// Custom editors use the same tracked field and stable action route.
    pub fn custom(
        &self,
        build: impl Fn(&Controls<'_>, &ReactiveField<M, S>) -> View + 'static,
    ) -> Region {
        let field = self.binding.clone();
        self.style.region(move |ui| build(ui, &field))
    }
}
impl<M: 'static, S: FieldSource<Value = bool>> Field<M, S> {
    pub fn switch(&self) -> Region {
        self.custom(|ui, f| ui.switch(f))
    }
    pub fn checkbox(&self, label: impl Into<String>) -> Region {
        let label = label.into();
        self.custom(move |ui, f| ui.checkbox(&label, f))
    }
    pub fn toggle(&self, label: impl Into<String>) -> Region {
        let label = label.into();
        self.custom(move |ui, f| ui.toggle(&label, f))
    }
}
impl<M: 'static, S: FieldSource<Value = f64>> Field<M, S> {
    pub fn slider(&self, range: NumericRange) -> Region {
        self.custom(move |ui, f| ui.slider(f, range))
    }
    pub fn number_input(&self, range: NumericRange) -> Region {
        self.custom(move |ui, f| ui.number_input(f, range))
    }
}
impl<M: 'static, S: FieldSource<Value = String>> Field<M, S> {
    pub fn on_submit(self, submit: impl Fn(&mut M, &str) + 'static) -> Self {
        self.binding
            .on_secondary(move |model, action: &TextInputEvent| {
                if let TextInputEvent::Submitted(text) = action {
                    submit(model, text);
                }
            });
        self
    }
    pub fn text_input(&self, placeholder: impl Into<String>) -> Region {
        let placeholder = placeholder.into();
        self.custom(move |ui, field| {
            field.editor(|value, id| {
                let mut spec = ui.input_spec(value, &placeholder, id);
                spec.revision = field.source().reset_revision();
                spec
            })
        })
    }
}
impl<M: 'static, S: FieldSource<Value = u64>> Field<M, S> {
    pub fn segmented(&self, choices: &[(u64, impl AsRef<str>)]) -> Region {
        let choices = owned_choices(choices);
        self.custom(move |ui, f| ui.segmented(f, &choices))
    }
    pub fn list(&self, choices: &[(u64, impl AsRef<str>)]) -> Region {
        let choices = owned_choices(choices);
        self.custom(move |ui, f| ui.list(f, &choices))
    }
    /// Each child keeps its own subscriptions. Only the selected child is mounted.
    pub fn tabs<L: Into<String>>(
        &self,
        pages: impl IntoIterator<Item = (u64, L, Region)>,
    ) -> Result<Region, crate::widgets::TabsError> {
        use crate::widgets::{TabId, TabsError};
        let mut children = std::collections::BTreeMap::new();
        let mut choices = Vec::new();
        for (id, label, region) in pages {
            if children.insert(id, region).is_some() {
                return Err(TabsError::DuplicateId(TabId(id)));
            }
            choices.push((id, label.into()));
        }
        let initial = self.get();
        if !children.contains_key(&initial) {
            return Err(TabsError::UnknownSelection(TabId(initial)));
        }
        Ok(self.custom(move |ui, f| {
            // External writes can clear the selection. Keep the header interactive.
            let selected = |id| children.contains_key(&id).then_some(TabId(id));
            ui.tabs(f, &choices, selected, |id| children[&id].view())
                .expect("unique tab IDs and a validated selection")
        }))
    }
}

fn owned_choices(choices: &[(u64, impl AsRef<str>)]) -> Vec<(u64, String)> {
    choices
        .iter()
        .map(|(id, label)| (*id, label.as_ref().to_owned()))
        .collect()
}
