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
use zui::ui::LayoutExt;
use zui::ui::ReactiveUi;
use zui::widgets::{NumericRange, TextView, column};

pub(crate) struct Settings {
    pub(crate) light: Property<bool>,
    size: FormField<f64, f64>,
    session: FormSession<f64>,
    tasks: Tasks<Self>,
    form: Region,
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
        let range = NumericRange::new(12.0, 48.0, 1.0).unwrap();
        let appearance = light.clone();
        let ui = ReactiveUi::new(scope, events, families).with_theme(move || {
            if appearance.get() {
                Theme::desktop_light()
            } else {
                Theme::desktop_dark()
            }
        });
        let enabled = ui.state(true);
        let saving = session.clone();
        let editors = ui
            .enabled_by(&enabled)
            .disabled_when(move || saving.is_saving());
        let preview_size = size.clone();
        let preview = ui.view(move |ui| {
            let mut label = TextView::themed(
                ui.theme(),
                "共享字号 · Shared font size",
                ui.font_families().to_vec(),
                TypeRole::Body,
            );
            label.style.font_size = preview_size.get() as f32;
            label.style.line_height = 1.4;
            View::new(label)
        });
        let draft = session.clone();
        let progress = session.clone();
        let save = ui
            .keyed("binding-save")
            .disabled_when(move || draft.is_saving() || !draft.is_dirty())
            .button_with(move || {
                if progress.is_saving() {
                    "正在保存…"
                } else {
                    "保存"
                }
                .into()
            })
            .on_click(Self::save)
            .build();
        let status = session.clone();
        let form = ui
            .column([
                ui.heading("字体设置"),
                ui.checkbox("允许编辑").bind(&enabled).build(),
                editors
                    .keyed("binding-size")
                    .slider(range)
                    .bind(&size)
                    .build(),
                editors.number_input(range).bind(&size).build(),
                preview,
                save,
                ui.text(move || status_text(&status)),
            ])
            .gap(14.0);
        Self {
            light,
            size,
            session,
            tasks,
            form,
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
        column([self.form.view()]).padding(24.0).build()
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
