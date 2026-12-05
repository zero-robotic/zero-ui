//! Shared edit state, pure derivation, typed bindings and background completion.
use std::time::Duration;
use zui::api::{layout::Edges, view::View};
use zui::app::{
    ViewAction,
    reactive::{Component, Events, Region, Tasks},
    state::{Computed, Property, Scope},
};
use zui::platform::{WindowEvent, WindowMetrics};
use zui::theme::{Theme, TypeRole};
use zui::types::Size;
use zui::widgets::{
    ButtonActivated, ButtonView, CheckBoxView, CheckState, NumberInputView, NumericRange,
    SliderView, TextView, column,
};

pub(crate) struct Settings {
    pub(crate) light: Property<bool>,
    size: Property<f64>,
    saved: Property<f64>,
    busy: Property<bool>,
    status: Property<String>,
    tasks: Tasks<Self>,
    form: Region,
    families: Vec<String>,
    smoke: Option<Duration>,
    deadline: Option<Duration>,
    external_completion: bool,
}
impl Settings {
    #[cfg(test)]
    pub(crate) fn values(&self) -> (f64, f64, bool) {
        (self.size.get(), self.saved.get(), self.busy.get())
    }

    pub(crate) fn create(
        scope: &Scope,
        events: &Events<Self>,
        tasks: Tasks<Self>,
        families: Vec<String>,
        smoke: Option<Duration>,
    ) -> Self {
        let light = scope.property(false);
        let size = scope.named_property("字号", 18.0);
        let saved = scope.property(18.0);
        let busy = scope.property(false);
        let status = scope.property("调整字号后保存；此示例只保存到内存。".to_string());
        let enabled = scope.property(CheckState::Checked);
        let slider = events.binding::<SliderView>(&size);
        let number = events.binding::<NumberInputView>(&size);
        let check = events.binding::<CheckBoxView>(&enabled);
        let save = events.on(|model: &mut Self, _: &ButtonActivated| {
            model.save();
            ViewAction::default()
        });
        let can_save = {
            let (size, saved, busy) = (size.clone(), saved.clone(), busy.clone());
            Computed::new(move || size.get() != saved.get() && !busy.get())
        };
        let form = {
            let light = light.clone();
            let (size, busy, status, families) =
                (size.clone(), busy.clone(), status.clone(), families.clone());
            Region::named("设置表单", move || {
                let theme = if light.get() {
                    Theme::desktop_light()
                } else {
                    Theme::desktop_dark()
                };
                let range = NumericRange::new(12.0, 48.0, 1.0).unwrap();
                let disabled = enabled.get() != CheckState::Checked || busy.get();
                let mut preview = TextView::themed(
                    &theme,
                    "共享字号 · Shared font size",
                    families.clone(),
                    TypeRole::Body,
                );
                preview.style.font_size = size.get() as f32;
                preview.style.line_height = 1.4;
                column([
                    check.view(|value, action| {
                        CheckBoxView::themed(&theme, "允许编辑", families.clone(), value, action)
                    }),
                    slider
                        .view(|value, action| {
                            let mut spec = SliderView::themed(&theme, range, value, action);
                            spec.disabled = disabled;
                            spec
                        })
                        .keyed("binding-size"),
                    number.view(|value, action| {
                        let mut spec =
                            NumberInputView::themed(&theme, value, range, families.clone(), action);
                        spec.editor.disabled = disabled;
                        spec.precision = 0;
                        spec
                    }),
                    View::new(preview),
                    save.view(|action| {
                        let mut spec = ButtonView::themed(
                            &theme,
                            if busy.get() {
                                "正在保存…"
                            } else {
                                "保存"
                            },
                            families.clone(),
                            action,
                        );
                        spec.disabled = !can_save.get();
                        spec
                    })
                    .keyed("binding-save"),
                    View::new(TextView::themed(
                        &theme,
                        status.get(),
                        families.clone(),
                        TypeRole::Body,
                    )),
                ])
                .style(|style| style.gap = Size::new(0.0, 14.0))
                .build()
            })
        };
        Self {
            light,
            size,
            saved,
            busy,
            status,
            tasks,
            form,
            families,
            smoke,
            deadline: None,
            external_completion: false,
        }
    }
    fn save(&mut self) {
        if self.busy.get() || self.size.get() == self.saved.get() {
            return;
        }
        let snapshot = self.size.get();
        self.busy.set(true).unwrap();
        self.status.set("正在处理设置快照…".into()).unwrap();
        // A real application replaces the worker with its persistence service.
        // The worker receives a snapshot; only the UI completion changes state.
        if let Err(error) = self.tasks.spawn(
            move || snapshot,
            |model, saved| {
                model.saved.set(saved).unwrap();
                model.busy.set(false).unwrap();
                model
                    .status
                    .set(format!("已保存到内存：字号 {saved:.0}"))
                    .unwrap();
                ViewAction::default()
            },
        ) {
            self.busy.set(false).unwrap();
            self.status
                .set(format!("无法启动保存任务：{error}"))
                .unwrap();
        }
    }
}
impl Component for Settings {
    fn view(&self) -> View {
        column([
            View::new(TextView::themed(
                &if self.light.get() {
                    Theme::desktop_light()
                } else {
                    Theme::desktop_dark()
                },
                "字体设置",
                self.families.clone(),
                TypeRole::Heading,
            )),
            self.form.view(),
        ])
        .style(|style| {
            style.padding = Edges::all(24.0);
            style.gap = Size::new(0.0, 20.0);
        })
        .build()
    }
    fn update(&mut self, event: WindowEvent, _: WindowMetrics, elapsed: Duration) -> ViewAction {
        if event == WindowEvent::ExternalWake && !self.busy.get() && self.saved.get() == 24.0 {
            self.external_completion = true;
        }
        if self.deadline.is_some_and(|deadline| elapsed >= deadline) {
            assert!(
                self.external_completion,
                "background completion did not externally wake the UI"
            );
        }
        if event == WindowEvent::CloseRequested
            || (self.deadline.is_some_and(|deadline| elapsed >= deadline))
        {
            return ViewAction::exit();
        }
        if let Some(duration) = self.smoke.filter(|_| event == WindowEvent::Resumed) {
            self.deadline = Some(elapsed + duration);
            self.size.set(24.0).unwrap();
            self.save();
            return ViewAction {
                window: zui::platform::WindowAction {
                    wake_at: self.deadline,
                    ..Default::default()
                },
                ..Default::default()
            };
        }
        ViewAction::default()
    }
}
#[cfg(test)]
mod tests;
