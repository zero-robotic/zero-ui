//! Shared edit state, pure derivation, typed bindings and background completion.
use std::time::Duration;
use zui::api::view::View;
use zui::app::{
    ViewAction,
    reactive::{Component, Events, FormField, FormSession, FormStatus, Region, Tasks},
    state::{Property, Scope},
};
use zui::platform::{WindowEvent, WindowMetrics};
use zui::theme::{Theme, TypeRole};
use zui::widgets::{
    ButtonActivated, ButtonView, CheckBoxView, CheckState, NumberInputView, NumericRange,
    SliderView, TextView, column,
};

pub(crate) struct Settings {
    pub(crate) light: Property<bool>,
    size: FormField<f64, f64>,
    session: FormSession<f64>,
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
        (
            self.size.get(),
            *self.session.confirmed(),
            self.session.is_saving(),
        )
    }

    pub(crate) fn create(
        scope: &Scope,
        events: &Events<Self>,
        tasks: Tasks<Self>,
        families: Vec<String>,
        smoke: Option<Duration>,
    ) -> Self {
        let light = scope.property(false);
        let session = FormSession::new(scope, 18.0);
        let size = session.field(|size| size, |size| size);
        let enabled = scope.property(CheckState::Checked);
        let slider = size.bind::<SliderView, _>(events);
        let number = size.bind::<NumberInputView, _>(events);
        let check = events.binding::<CheckBoxView>(&enabled);
        let save = events.on(|model: &mut Self, _: &ButtonActivated| {
            model.save();
            ViewAction::default()
        });
        let form = {
            let light = light.clone();
            let (size, session, families) = (size.clone(), session.clone(), families.clone());
            Region::named("设置表单", move || {
                let theme = if light.get() {
                    Theme::desktop_light()
                } else {
                    Theme::desktop_dark()
                };
                let range = NumericRange::new(12.0, 48.0, 1.0).unwrap();
                let busy = session.is_saving();
                let disabled = enabled.get() != CheckState::Checked || busy;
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
                            if busy { "正在保存…" } else { "保存" },
                            families.clone(),
                            action,
                        );
                        spec.disabled = busy || !session.is_dirty();
                        spec
                    })
                    .keyed("binding-save"),
                    View::new(TextView::themed(
                        &theme,
                        status_text(&session),
                        families.clone(),
                        TypeRole::Body,
                    )),
                ])
                .gap_xy(0.0, 14.0)
                .build()
            })
        };
        Self {
            light,
            size,
            session,
            tasks,
            form,
            families,
            smoke,
            deadline: None,
            external_completion: false,
        }
    }
    fn save(&mut self) {
        if !self.session.is_dirty() {
            return;
        }
        // The sample persists to memory. A business worker can replace the
        // final closure with its persistence service.
        self.session
            .save(&self.tasks, |model| &model.session, |_| Ok(()), |_| Ok(()))
            .unwrap();
    }
}

fn status_text(session: &FormSession<f64>) -> String {
    match session.status() {
        FormStatus::Saving => "正在处理设置快照…".into(),
        FormStatus::Saved => format!("已保存到内存：字号 {:.0}", session.confirmed()),
        FormStatus::Invalid(errors) => errors.message.unwrap_or_default(),
        FormStatus::Failed(errors) => {
            format!("无法启动保存任务：{}", errors.message.unwrap_or_default())
        }
        FormStatus::Idle => "调整字号后保存；此示例只保存到内存。".into(),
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
        .padding(24.0)
        .gap_xy(0.0, 20.0)
        .build()
    }
    fn update(&mut self, event: WindowEvent, _: WindowMetrics, elapsed: Duration) -> ViewAction {
        if event == WindowEvent::ExternalWake
            && !self.session.is_saving()
            && *self.session.confirmed() == 24.0
        {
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
