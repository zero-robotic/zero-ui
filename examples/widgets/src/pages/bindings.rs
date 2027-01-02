//! Shared form draft and preview. The shell supplies the save operation.
use zui::{
    api::view::View,
    app::{
        reactive::{FormField, FormSession, FormStatus, Region},
        state::Property,
    },
    theme::TypeRole,
    ui::{LayoutExt, ReactiveUi},
    widgets::{NumericRange, TextView},
};

pub(super) fn view<M: 'static>(
    ui: &ReactiveUi<'_, M>,
    session: &FormSession<f64>,
    size: &FormField<f64, f64>,
    sample: &Property<String>,
    save: impl Fn(&mut M) + 'static,
) -> Region {
    let range = NumericRange::new(12.0, 48.0, 1.0).unwrap();
    let enabled = ui.state(true);
    let saving = session.clone();
    let editors = ui
        .enabled_by(&enabled)
        .disabled_when(move || saving.is_saving());
    let preview_size = size.clone();
    let sample = sample.clone();
    let preview = ui.keyed("binding-preview").view(move |ui| {
        let mut label = TextView::themed(
            ui.theme(),
            sample.get(),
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
        .on_click(save)
        .build();
    let status = session.clone();
    ui.column([
        ui.heading("字体设置"),
        ui.checkbox("允许编辑").bind(&enabled).build(),
        editors
            .keyed("binding-size")
            .slider(range)
            .bind(size)
            .build(),
        editors.number_input(range).bind(size).build(),
        preview,
        save,
        ui.text(move || status_text(&status)),
    ])
    .padding(24.)
    .gap(14.0)
}

pub(super) fn status_text(session: &FormSession<f64>) -> String {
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
