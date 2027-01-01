//! Build once alongside component state. Each control owns its event lifetime
//! and observes only the values read while describing that control.
use super::Controls;
use crate::{
    api::{
        action::ValueView,
        view::{Key, View},
    },
    app::{
        ViewAction,
        reactive::{Events, FieldSource, ReactiveField, Region},
        state::WriteError,
    },
    theme::Theme,
    widgets::{ButtonActivated, ButtonView, NumericRange, TextInputEvent, TextInputView, column},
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
    events: &'a Events<M>,
    style: Style,
}

impl<'a, M: 'static> ReactiveUi<'a, M> {
    pub fn new(events: &'a Events<M>, families: Vec<String>) -> Self {
        Self {
            events,
            style: Style {
                theme: Rc::new(Theme::desktop_dark),
                families: families.into(),
                disabled: None,
                key: None,
            },
        }
    }
    pub fn with_theme(mut self, theme: impl Fn() -> Theme + 'static) -> Self {
        self.style.theme = Rc::new(theme);
        self
    }
    pub fn keyed(&self, key: impl Into<Key>) -> Self {
        Self {
            events: self.events,
            style: Style {
                key: Some(key.into()),
                ..self.style.clone()
            },
        }
    }
    /// Enable a group of editors from a shared checkbox or switch.
    pub fn enabled_by(&self, source: &impl FieldSource<Value = bool>) -> Self {
        let source = source.clone();
        self.disabled_when(move || !source.read())
    }
    pub fn disabled_when(&self, condition: impl Fn() -> bool + 'static) -> Self {
        let mut style = self.style.clone();
        let parent = style.disabled.take();
        style.disabled = Some(Rc::new(move || {
            parent.as_ref().is_some_and(|f| f()) || condition()
        }));
        Self {
            events: self.events,
            style,
        }
    }

    /// Apply business logic once after an accepted, changed editor value.
    /// Programmatic writes to the original source never trigger this callback.
    pub fn on_change<S: FieldSource, F: Fn(S::Value) + 'static>(
        &self,
        source: &S,
        changed: F,
    ) -> impl FieldSource<Value = S::Value> + use<S, M, F> {
        Observed {
            source: source.clone(),
            changed: Rc::new(changed),
        }
    }

    /// Custom views and derived labels use the same observation boundary.
    pub fn view(&self, describe: impl Fn(&Controls<'_>) -> View + 'static) -> Region {
        let style = self.style.clone();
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

    /// Also supports third-party FieldEditor implementations.
    pub fn editor<S: FieldSource>(
        &self,
        source: &S,
        build: impl Fn(&Controls<'_>, &ReactiveField<M, S>) -> View + 'static,
    ) -> Region {
        let field = self.events.field(source);
        self.view(move |ui| build(ui, &field))
    }

    /// Reformat a property or form field without manually cloning its handle.
    pub fn display<S: FieldSource>(
        &self,
        source: &S,
        format: impl Fn(S::Value) -> String + 'static,
    ) -> Region {
        let source = source.clone();
        self.view(move |ui| ui.text(format(source.read())))
    }
    pub fn text(&self, text: impl Fn() -> String + 'static) -> Region {
        self.view(move |ui| ui.text(text()))
    }
    pub fn heading(&self, label: impl Into<String>) -> Region {
        let label = label.into();
        self.view(move |ui| ui.heading(&label))
    }
    pub fn slider(&self, source: &impl FieldSource<Value = f64>, range: NumericRange) -> Region {
        self.editor(source, move |ui, field| ui.slider(field, range))
    }
    pub fn number_input(
        &self,
        source: &impl FieldSource<Value = f64>,
        range: NumericRange,
    ) -> Region {
        self.editor(source, move |ui, field| ui.number_input(field, range))
    }
    pub fn switch(&self, source: &impl FieldSource<Value = bool>) -> Region {
        self.editor(source, |ui, field| ui.switch(field))
    }
    pub fn checkbox(
        &self,
        label: impl Into<String>,
        source: &impl FieldSource<Value = bool>,
    ) -> Region {
        let label = label.into();
        self.editor(source, move |ui, field| ui.checkbox(&label, field))
    }
    pub fn toggle(
        &self,
        label: impl Into<String>,
        source: &impl FieldSource<Value = bool>,
    ) -> Region {
        let label = label.into();
        self.editor(source, move |ui, field| ui.toggle(&label, field))
    }
    pub fn text_input(
        &self,
        source: &impl FieldSource<Value = String>,
        placeholder: impl Into<String>,
    ) -> Region {
        let placeholder = placeholder.into();
        self.editor(source, move |ui, field| ui.text_input(field, &placeholder))
    }
    /// Text changes update the field. Enter submits without writing it twice.
    pub fn text_input_on_submit(
        &self,
        source: &impl FieldSource<Value = String>,
        placeholder: impl Into<String>,
        submit: impl Fn(&mut M, &str) + 'static,
    ) -> Region {
        let input = source.clone();
        let target = source.clone();
        let placeholder = placeholder.into();
        let event = self.events.on(move |model, action: &TextInputEvent| {
            if let Some(value) = TextInputView::requested_value(action) {
                let _ = target.write(value);
            } else if let TextInputEvent::Submitted(text) = action {
                submit(model, text);
            }
            ViewAction::default()
        });
        self.view(move |ui| event.view(|id| ui.input_spec(input.read(), &placeholder, id)))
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
        self.view(move |ui| {
            click.view(|id| {
                let mut spec =
                    ButtonView::themed(ui.theme(), label(), ui.font_families().to_vec(), id);
                spec.disabled = ui.disabled;
                spec
            })
        })
    }

    /// Keep child subscriptions alive without subscribing the layout to child state.
    pub fn column(&self, children: impl IntoIterator<Item = Region>, gap: f64) -> Region {
        let children: Vec<_> = children.into_iter().collect();
        let key = self.style.key.clone();
        Region::new(move || {
            let mut view = column(children.iter().map(Region::view))
                .gap_xy(0., gap)
                .build();
            view.key = key.clone();
            view
        })
    }
}

#[derive(Clone)]
struct Observed<S: FieldSource> {
    source: S,
    changed: Rc<dyn Fn(S::Value)>,
}
impl<S: FieldSource> FieldSource for Observed<S> {
    type Value = S::Value;
    fn read(&self) -> Self::Value {
        self.source.read()
    }
    fn write(&self, value: Self::Value) -> Result<bool, WriteError> {
        let changed = self.source.write(value)?;
        if changed {
            (self.changed)(self.source.read());
        }
        Ok(changed)
    }
}
