use super::*;
use crate::{
    app::reactive::{Connection, Emitter, Signal},
    types::Color,
    widgets::{Date, Time},
};
use std::cell::OnceCell;

impl<M: 'static> ReactiveUi<'_, M> {
    pub fn connect<T: 'static>(
        &self,
        signal: Signal<M, T>,
        slot: impl Fn(&mut M, T) + 'static,
    ) -> Connection {
        signal.connect(self.scope.token(), slot)
    }
    pub fn emitter<T: Clone + 'static>(&self) -> Emitter<M, T> {
        Emitter::new(self.scope.token())
    }
    pub fn label(&self, text: impl Into<String>) -> Label<M> {
        Label {
            style: self.style.clone(),
            text: Rc::new(self.state(text.into())),
            marker: std::marker::PhantomData,
        }
    }
    pub fn button(&self, label: impl Into<String>) -> Button<M> {
        let label = label.into();
        self.button_with(move || label.clone())
    }
    pub fn button_with(&self, label: impl Fn() -> String + 'static) -> Button<M> {
        Button {
            events: self.events.clone(),
            style: self.style.clone(),
            label: Box::new(label),
            click: self.emitter(),
        }
    }
    fn editor<T: Clone + PartialEq + 'static>(
        &self,
        initial: T,
        render: impl FnOnce(&Bound<M, Source<T>>) -> Region + 'static,
    ) -> Editor<M, T> {
        Editor {
            events: self.events.clone(),
            style: self.style.clone(),
            value: Value::Local(initial),
            render: Box::new(render),
            edited: Default::default(),
            changed: Default::default(),
            submitted: Default::default(),
            target: Default::default(),
        }
    }
    pub fn checkbox(&self, label: impl Into<String>) -> Editor<M, bool> {
        let label = label.into();
        self.editor(false, move |b| {
            b.custom(move |ui, f| ui.checkbox(&label, f))
        })
    }
    pub fn toggle(&self, label: impl Into<String>) -> Editor<M, bool> {
        let label = label.into();
        self.editor(false, move |b| b.custom(move |ui, f| ui.toggle(&label, f)))
    }
    pub fn switch(&self) -> Editor<M, bool> {
        self.editor(false, |b| b.custom(|ui, f| ui.switch(f)))
    }
    pub fn slider(&self, range: NumericRange) -> Editor<M, f64> {
        self.editor(range.min(), move |b| {
            b.custom(move |ui, f| ui.slider(f, range))
        })
    }
    pub fn number_input(&self, range: NumericRange) -> Editor<M, f64> {
        self.editor(range.min(), move |b| {
            b.custom(move |ui, f| ui.number_input(f, range))
        })
    }
    pub fn stepper(&self, range: NumericRange) -> Editor<M, f64> {
        self.editor(range.min(), move |b| b.stepper(range))
    }
    pub fn text_input(&self, placeholder: impl Into<String>) -> Editor<M, String> {
        let placeholder = placeholder.into();
        self.editor(String::new(), move |b| b.text_input(placeholder))
    }
    pub fn text_area(&self, lines: u16) -> Editor<M, String> {
        self.editor(String::new(), move |b| b.text_area(lines))
    }
    pub fn date_picker(&self, date: Date) -> Editor<M, Date> {
        self.editor(date, Bound::date_picker)
    }
    pub fn time_picker(&self, time: Time) -> Editor<M, Time> {
        self.editor(time, Bound::time_picker)
    }
    pub fn color_picker(&self, color: Color) -> Editor<M, Color> {
        self.editor(color, Bound::color_picker)
    }
    pub fn combo_box(&self, choices: &[(u64, impl AsRef<str>)]) -> Editor<M, u64> {
        let choices = owned_choices(choices);
        self.editor(choices.first().map_or(0, |c| c.0), move |b| {
            b.combo_box(choices)
        })
    }
    pub fn segmented(&self, choices: &[(u64, impl AsRef<str>)]) -> Editor<M, u64> {
        let choices = owned_choices(choices);
        self.editor(choices.first().map_or(0, |c| c.0), move |b| {
            b.custom(move |ui, f| ui.segmented(f, &choices))
        })
    }
    pub fn list(&self, choices: &[(u64, impl AsRef<str>)]) -> Editor<M, u64> {
        let choices = owned_choices(choices);
        self.editor(choices.first().map_or(0, |c| c.0), move |b| {
            b.custom(move |ui, f| ui.list(f, &choices))
        })
    }
}

/// A label with a weak text slot for one-way connections.
#[must_use]
pub struct Label<M> {
    style: Style,
    text: Rc<Property<String>>,
    marker: std::marker::PhantomData<fn(&mut M)>,
}
impl<M: 'static> Label<M> {
    pub fn set_text(&self) -> impl Fn(&mut M, String) + use<M> {
        let target = Rc::downgrade(&self.text);
        move |_, text| {
            if let Some(target) = target.upgrade() {
                let _ = target.set(text);
            }
        }
    }
    pub fn build(self) -> Region {
        self.style.region(move |ui| ui.text(self.text.get()))
    }
}
#[must_use]
pub struct Button<M> {
    events: Events<M>,
    style: Style,
    label: Box<dyn Fn() -> String>,
    click: Emitter<M, ()>,
}
impl<M: 'static> Button<M> {
    pub fn clicked(&self) -> Signal<M, ()> {
        self.click.signal()
    }
    pub fn on_click(self, slot: impl Fn(&mut M) + 'static) -> Self {
        self.clicked()
            .connect(self.events.scope().clone(), move |m, ()| slot(m));
        self
    }
    pub fn enabled(mut self, source: &(impl Clone + FieldSource<Value = bool>)) -> Self {
        self.style.enabled(source);
        self
    }
    pub fn build(self) -> Region {
        let click = self.events.on(move |model, _: &ButtonActivated| {
            self.click.emit(model, ());
            ViewAction::default()
        });
        self.style.button(click, self.label)
    }
}

type Source<T> = Rc<dyn FieldSource<Value = T>>;
enum Value<T> {
    Local(T),
    Shared(Source<T>),
}
type Render<M, T> = dyn FnOnce(&Bound<M, Source<T>>) -> Region;

/// A single control with optional shared storage and lazy signal endpoints.
#[must_use]
pub struct Editor<M, T: Clone + PartialEq + 'static> {
    events: Events<M>,
    style: Style,
    value: Value<T>,
    render: Box<Render<M, T>>,
    edited: OnceCell<Emitter<M, T>>,
    changed: OnceCell<Emitter<M, T>>,
    submitted: OnceCell<Emitter<M, String>>,
    target: OnceCell<Rc<OnceCell<Source<T>>>>,
}
impl<M: 'static, T: Clone + PartialEq + 'static> Editor<M, T> {
    pub fn value(mut self, value: T) -> Self {
        self.value = Value::Local(value);
        self
    }
    pub fn bind(mut self, source: &(impl Clone + FieldSource<Value = T>)) -> Self {
        self.value = Value::Shared(Rc::new(source.clone()));
        self
    }
    /// Accepted user edits originating in this control only.
    pub fn value_edited(&self) -> Signal<M, T> {
        self.edited
            .get_or_init(|| Emitter::new(self.events.scope().clone()))
            .signal()
    }
    /// Distinct final values, including programmatic writes, at UI dispatch boundaries.
    pub fn value_changed(&self) -> Signal<M, T> {
        self.changed
            .get_or_init(|| Emitter::new(self.events.scope().clone()))
            .signal()
    }
    pub fn on_change(self, slot: impl Fn(&mut M, T) + 'static) -> Self {
        self.value_changed()
            .connect(self.events.scope().clone(), slot);
        self
    }
    pub fn on_edit(self, slot: impl Fn(&mut M, T) + 'static) -> Self {
        self.value_edited()
            .connect(self.events.scope().clone(), slot);
        self
    }
    /// Set a constant value in response to a button click.
    pub fn set_to(&self, value: T) -> impl Fn(&mut M, ()) + use<M, T> {
        let set = self.set_value();
        move |model, ()| set(model, value.clone())
    }
    /// Weak slot. Dropping the region makes the slot inert, including for shared storage.
    pub fn set_value(&self) -> impl Fn(&mut M, T) + use<M, T> {
        let target = Rc::downgrade(self.target.get_or_init(Default::default));
        let owner = self.events.scope().clone();
        move |_, value| {
            if owner.is_alive()
                && let Some(target) = target.upgrade()
                && let Some(source) = target.get()
            {
                let _ = source.write(value);
            }
        }
    }
    pub fn enabled(mut self, source: &(impl Clone + FieldSource<Value = bool>)) -> Self {
        self.style.enabled(source);
        self
    }
    pub fn build(self) -> Region {
        let source: Source<T> = match self.value {
            Value::Local(value) => Rc::new(self.events.scope().property(value)),
            Value::Shared(source) => source,
        };
        let binding = self.events.editor(&source, self.edited.into_inner());
        if let Some(submitted) = self.submitted.into_inner() {
            binding.on_secondary(move |model, event: &TextInputEvent| {
                if let TextInputEvent::Submitted(text) = event {
                    submitted.emit(model, text.clone())
                }
            });
        }
        let target = self.target.into_inner();
        if let Some(target) = &target {
            target.get_or_init(|| source.clone());
        }
        let watch = self.changed.into_inner().map(|changed| {
            self.events.watch(
                move || source.read(),
                move |model, value| changed.emit(model, value),
            )
        });
        let region = (self.render)(&Bound {
            binding,
            style: self.style,
        });
        if watch.is_none() && target.is_none() {
            return region;
        }
        region.map_view(move |view| {
            let _keep = (&watch, &target);
            view
        })
    }
}
impl<M: 'static> Editor<M, String> {
    pub fn submitted(&self) -> Signal<M, String> {
        self.submitted
            .get_or_init(|| Emitter::new(self.events.scope().clone()))
            .signal()
    }
    pub fn on_submit(self, slot: impl Fn(&mut M, String) + 'static) -> Self {
        self.submitted().connect(self.events.scope().clone(), slot);
        self
    }
}
