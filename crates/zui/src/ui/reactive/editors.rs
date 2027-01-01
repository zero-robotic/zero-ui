//! Bound-backed composite editors and the window-local popup layer.
use super::{Bound, Controls, FieldSource, Property, Rc, ReactiveUi, Region, View, ViewAction};
use crate::{
    api::{action::ActionId, layout::Dimension},
    types::{Color, Rect},
    widgets::*,
};
use std::rc::Weak;

struct Popup {
    lifetime: Property<()>,
    id: ActionId,
    panel: Region,
}
#[derive(Clone)]
pub(super) struct Active {
    anchor: Rect,
    popup: Weak<Popup>,
}
impl PartialEq for Active {
    fn eq(&self, other: &Self) -> bool {
        self.anchor == other.anchor && self.popup.ptr_eq(&other.popup)
    }
}
impl<M: 'static> ReactiveUi<'_, M> {
    /// Wrap a manually mounted component once. Desktop panels and pages do this automatically.
    pub fn root(&self, body: Region) -> Region {
        let active = self.style.popup.clone();
        Region::new(move || {
            let mut views = vec![body.view()];
            if let Some(layer) = active.get()
                && let Some(popup) = layer.popup.upgrade()
            {
                popup.lifetime.get();
                views.push(popup.panel.view());
            }
            stack(views)
                .style(|s| {
                    s.width = Dimension::Percent(1.);
                    s.height = Dimension::Percent(1.);
                })
                .build()
        })
    }
}

enum Response<T> {
    Open,
    Stay,
    Select(T),
}
impl<M: 'static, S: Clone + FieldSource> Bound<M, S> {
    fn picker<E: 'static>(
        &self,
        update: impl Fn(&E) -> Response<S::Value> + 'static,
        trigger: impl Fn(&Controls<'_>, S::Value, ActionId) -> View + 'static,
        panel: impl Fn(&Controls<'_>, S::Value, ActionId, Rect, ActionId) -> View + 'static,
    ) -> Region {
        let events = self.binding.events();
        let active = self.style.popup.clone();
        let close = active.clone();
        let dismiss = events.on(move |_, _: &PopupDismissed| {
            let _ = close.set(None);
            ViewAction::default()
        });
        let binding = self.binding.clone();
        let source = self.source().clone();
        let style = self.style.clone();
        let placement = active.clone();
        let popup = Rc::new_cyclic(|weak: &Weak<Popup>| {
            let owner = weak.clone();
            let event = events.on_at(move |model, event: &E, anchor| {
                match update(event) {
                    Response::Open => {
                        let _ = active.set(Some(Active {
                            popup: owner.clone(),
                            anchor,
                        }));
                    }
                    Response::Stay => {}
                    Response::Select(value) => {
                        let _ = active.set(None);
                        binding.edit(model, value);
                    }
                }
                ViewAction::default()
            });

            Popup {
                lifetime: events.scope().property(()),
                id: event.id(),
                panel: Region::new(move || {
                    let anchor = placement.get().expect("mounted popup").anchor;
                    let theme = (style.theme)();
                    let ui = Controls::new(&theme, &style.families)
                        .disabled(style.disabled.as_ref().is_some_and(|f| f()));
                    panel(&ui, source.read(), event.id(), anchor, dismiss.id())
                }),
            }
        });

        let source = self.source().clone();
        self.style
            .region(move |ui| trigger(ui, source.read(), popup.id))
    }
}

impl<M: 'static, S: Clone + FieldSource<Value = Date>> Bound<M, S> {
    pub fn date_picker(&self) -> Region {
        let month = self.binding.events().scope().property(None);
        let current = month.clone();
        self.picker(
            move |event: &DateEvent| match *event {
                DateEvent::Open => {
                    let _ = current.set(None);
                    Response::Open
                }
                DateEvent::MonthChanged { year, month } => {
                    let _ = current.set(Some((year, month)));
                    Response::Stay
                }
                DateEvent::Selected(date) => Response::Select(date),
            },
            |ui, date, id| {
                let mut picker = DatePickerView::themed(ui.theme, date, ui.families.to_vec(), id);
                picker.calendar.disabled = ui.disabled;
                picker.build().unwrap_or_else(|e| ui.text(e.to_string()))
            },
            move |ui, date, id, anchor, dismiss| {
                let mut picker = DatePickerView::themed(ui.theme, date, ui.families.to_vec(), id);
                picker.calendar.disabled = ui.disabled;
                if let Some((year, m)) = month.get() {
                    picker.calendar.year = year;
                    picker.calendar.month = m;
                }
                picker
                    .popup(anchor, dismiss)
                    .unwrap_or_else(|e| ui.text(e.to_string()))
            },
        )
    }
}
impl<M: 'static, S: Clone + FieldSource<Value = u64>> Bound<M, S> {
    pub fn combo_box(&self, choices: Vec<(u64, String)>) -> Region {
        let items: Vec<_> = choices
            .into_iter()
            .map(|(id, title)| ListItem::new(ListItemId(id), title))
            .collect();
        let build = move |ui: &Controls<'_>, value, id| {
            let mut combo = ComboBoxView::themed(
                ui.theme,
                items.clone(),
                Some(ListItemId(value)),
                ui.families.to_vec(),
                id,
            );
            combo.list.disabled = ui.disabled;
            combo
        };
        let query = self.binding.events().scope().property(String::new());
        let edit = query.clone();
        let button = build.clone();
        self.picker(
            move |event: &ComboBoxEvent| match event {
                ComboBoxEvent::Open => {
                    let _ = edit.set(String::new());
                    Response::Open
                }
                ComboBoxEvent::QueryChanged(q) => {
                    let _ = edit.set(q.clone());
                    Response::Stay
                }
                ComboBoxEvent::Selected(id) => Response::Select(id.0),
                _ => Response::Stay,
            },
            move |ui, v, id| button(ui, v, id).build(),
            move |ui, v, id, anchor, dismiss| {
                let mut combo = build(ui, v, id);
                combo.query = query.get();
                combo.popup(anchor, 240., dismiss)
            },
        )
    }
}
impl<M: 'static, S: Clone + FieldSource<Value = Color>> Bound<M, S> {
    pub fn color_picker(&self) -> Region {
        self.custom(|ui, f| ui.color_picker(f))
    }
}
impl<M: 'static, S: Clone + FieldSource<Value = Time>> Bound<M, S> {
    pub fn time_picker(&self) -> Region {
        self.custom(|ui, f| ui.time_picker(f).unwrap_or_else(|e| ui.text(e.to_string())))
    }
}
impl<M: 'static, S: Clone + FieldSource<Value = String>> Bound<M, S> {
    pub fn text_area(&self, lines: u16) -> Region {
        self.custom(move |ui, f| ui.text_area(f, lines, f.source().reset_revision()))
    }
}
impl<M: 'static, S: Clone + FieldSource<Value = f64>> Bound<M, S> {
    pub fn stepper(&self, range: NumericRange) -> Region {
        self.custom(move |ui, f| {
            ui.stepper(f, range)
                .unwrap_or_else(|e| ui.text(e.to_string()))
        })
    }
}
