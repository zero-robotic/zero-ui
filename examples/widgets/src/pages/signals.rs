//! Direct slots, filtered submissions and a listener owned by a conditional child.
use zui::{
    app::{
        reactive::{Region, Signal},
        state::Property,
    },
    ui::{LayoutExt, ReactiveUi},
};

pub(super) fn view<M: 'static>(ui: &ReactiveUi<'_, M>, sample: &Property<String>) -> Region {
    let input = ui
        .keyed("sample-input")
        .text_input("输入预览文字，按 Enter 应用");
    let clear = ui.keyed("sample-clear").button("清空输入");
    let length = ui.label("已输入 0 个字符");

    ui.connect(clear.clicked(), input.set_to(String::new()));
    ui.connect(
        input
            .value_changed()
            .map(|text| format!("已输入 {} 个字符", text.chars().count())),
        length.set_text(),
    );

    // Only accepted submissions change the preview on both pages.
    let accepted = input
        .submitted()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    let shared = sample.clone();
    ui.connect(accepted.clone(), move |_, text| {
        shared.set(text).unwrap();
    });
    ui.connect(accepted.clone().map(|_| String::new()), input.set_value());

    let show_stats = ui.state(true);
    ui.column([
        ui.heading("编辑预览文字"),
        ui.row([input.build().flex(1.), clear.build()])
            .align_center()
            .gap(12.),
        length.build(),
        ui.heading("已应用的文字"),
        ui.display(sample, |text| text),
        ui.text(|| "在「状态与绑定」页可调整这段文字的字号。空白提交会被忽略。".into()),
        ui.keyed("sample-stats")
            .checkbox("统计提交次数，关闭后重置")
            .bind(&show_stats)
            .build(),
        ui.when(&show_stats, move |child| counter(child, accepted.clone())),
    ])
    .padding(24.)
    .gap(14.)
}

fn counter<M: 'static>(ui: &ReactiveUi<'_, M>, submitted: Signal<M, String>) -> Region {
    let total = ui.state(0_u64);
    let output = ui
        .keyed("sample-count")
        .display(&total, |n| format!("本次已提交 {n} 次"));
    // The child's scope disconnects this slot when the checkbox is cleared.
    ui.connect(submitted, move |_, _| {
        total.set(total.get() + 1).unwrap();
    });
    output
}

#[cfg(test)]
mod tests;
