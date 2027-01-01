//! Controls own their event routes. Binding a shared value is optional.
mod control;
pub use control::{Button, Editor, Label};
mod components;
mod editors;
mod table;
use super::Controls;
use crate::{
    api::{
        action::EditField,
        view::{Key, View},
    },
    app::{
        ViewAction,
        reactive::{Event, Events, FieldSource, ReactiveField, Region},
        state::{Property, Scope},
    },
    theme::Theme,
    widgets::{ButtonActivated, ButtonView, NumericRange, TextInputEvent, column, row},
};
use std::rc::Rc;
pub use table::TableEditor;

#[derive(Clone)]
struct Style {
    popup: Property<Option<editors::Active>>,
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
                popup: scope.property(None),
                theme: Rc::new(Theme::desktop_dark),
                families: families.into(),
                disabled: None,
                key: None,
            },
        }
    }
    pub fn tasks(&self) -> &crate::app::reactive::Tasks<M> {
        self.events.tasks()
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
    pub fn enabled_by<S: Clone + FieldSource<Value = bool>>(&self, field: &S) -> Self {
        let source = field.clone();
        self.disabled_when(move || !source.read())
    }
    pub fn disabled_when(&self, condition: impl Fn() -> bool + 'static) -> Self {
        let mut style = self.style.clone();
        style.disable_when(condition);
        Self {
            scope: self.scope,
            events: self.events,
            style,
        }
    }

    /// Shared state is only needed when another reader or writer needs access.
    pub fn state<T>(&self, initial: T) -> Property<T> {
        self.scope.property(initial)
    }

    fn bound<S: Clone + FieldSource>(&self, source: &S) -> Bound<M, S> {
        Bound {
            binding: self.events.field(source),
            style: self.style.clone(),
        }
    }

    pub fn custom<S: Clone + FieldSource>(
        &self,
        source: &S,
        build: impl Fn(&Controls<'_>, &ReactiveField<M, S>) -> View + 'static,
    ) -> Region {
        self.bound(source).custom(build)
    }

    pub fn view(&self, describe: impl Fn(&Controls<'_>) -> View + 'static) -> Region {
        self.style.region(describe)
    }
    pub fn text(&self, text: impl Fn() -> String + 'static) -> Region {
        self.view(move |ui| ui.text(text()))
    }
    pub fn display<S: Clone + FieldSource>(
        &self,
        source: &S,
        format: impl Fn(S::Value) -> String + 'static,
    ) -> Region {
        let source = source.clone();
        self.text(move || format(source.read()))
    }
    pub fn heading(&self, label: impl Into<String>) -> Region {
        let label = label.into();
        self.view(move |ui| ui.heading(&label))
    }
    /// Keep child subscriptions alive without subscribing the layout to child state.
    pub fn column(&self, children: impl IntoIterator<Item = Region>) -> Region {
        self.layout(children, move |items| column(items).build())
    }
    pub fn row(&self, children: impl IntoIterator<Item = Region>) -> Region {
        self.layout(children, move |items| row(items).build())
    }
    pub fn stack(&self, children: impl IntoIterator<Item = Region>) -> Region {
        self.layout(children, |items| crate::widgets::stack(items).build())
    }
    pub fn grid(
        &self,
        columns: impl IntoIterator<Item = crate::api::layout::Track>,
        children: impl IntoIterator<Item = Region>,
    ) -> Region {
        let columns: Vec<_> = columns.into_iter().collect();
        self.layout(children, move |items| {
            crate::widgets::grid(columns.iter().copied(), items).build()
        })
    }
    pub fn scroll(&self, content: Region) -> Region {
        let key = self.style.key.clone();
        Region::new(move || {
            let mut view = crate::widgets::ScrollView::vertical(content.view()).build();
            view.key = key.clone();
            view
        })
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
    fn disable_when(&mut self, condition: impl Fn() -> bool + 'static) {
        let parent = self.disabled.take();
        self.disabled = Some(Rc::new(move || {
            parent.as_ref().is_some_and(|f| f()) || condition()
        }));
    }
    fn enabled(&mut self, source: &(impl Clone + FieldSource<Value = bool>)) {
        let source = source.clone();
        self.disable_when(move || !source.read())
    }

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

struct Bound<M, S: Clone + FieldSource> {
    binding: ReactiveField<M, S>,
    style: Style,
}
impl<M: 'static, S: Clone + FieldSource> Bound<M, S> {
    fn source(&self) -> &S {
        self.binding.source()
    }
    pub fn custom(
        &self,
        build: impl Fn(&Controls<'_>, &ReactiveField<M, S>) -> View + 'static,
    ) -> Region {
        let field = self.binding.clone();
        self.style.region(move |ui| build(ui, &field))
    }
}
impl<M: 'static, S: Clone + FieldSource<Value = String>> Bound<M, S> {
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
impl<M: 'static> ReactiveUi<'_, M> {
    /// Each child keeps its own subscriptions. Only the selected child is mounted.
    pub fn tabs<L: Into<String>>(
        &self,
        selection: &(impl Clone + FieldSource<Value = u64>),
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
        let initial = selection.read();
        if !children.contains_key(&initial) {
            return Err(TabsError::UnknownSelection(TabId(initial)));
        }
        Ok(self.custom(selection, move |ui, f| {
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
