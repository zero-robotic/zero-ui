use crate::app::Message;
use zui::{
    api::{
        layout::{Dimension, Edges},
        view::View,
    },
    theme::{ColorRole, Space, TypeRole},
    ui::Ui,
    widgets::*,
};
#[derive(Clone)]
pub(crate) struct State {
    pub details: CheckState,
    pub mode: RadioOptionId,
    pub level: f64,
    pub input: String,
}
impl Default for State {
    fn default() -> Self {
        Self {
            details: CheckState::Checked,
            mode: RadioOptionId(1),
            level: 50.0,
            input: "ZUI 中文输入".into(),
        }
    }
}
impl State {
    pub(crate) fn view(&self, ui: &Ui<'_, Message>) -> View {
        let theme = ui.theme();
        let families = ui.font_families();
        let range = NumericRange::new(0.0, 100.0, 5.0).expect("constant range");
        let mut title = TextView::themed(theme, "基础控件", families.to_vec(), TypeRole::Heading);
        title.color = theme.color(ColorRole::Accent);
        let body = ui.text("Slider / Stepper 共享数值并同步进度条；Tab 切换焦点。");
        let caption = ui.label(
            if self.details == CheckState::Checked {
                if self.mode == RadioOptionId(1) {
                    "运行模式：自动 · View → 布局与排版 → CPU / GPU"
                } else {
                    "运行模式：手动 · View → 布局与排版 → CPU / GPU"
                }
            } else {
                "详细说明已关闭"
            },
            TypeRole::Caption,
        );
        let stepper = ui
            .route(
                |action| {
                    let mut stepper =
                        StepperView::themed(theme, families.to_vec(), self.level, range, action);
                    stepper.display = Some(format!("{:.0}%", self.level));
                    stepper
                        .build()
                        .expect("model level remains within the shared range")
                },
                |event: &StepperChanged| Some(Message::SetLevel(event.value)),
            )
            .keyed("level-stepper");
        column([
            View::new(title).keyed("title"),
            Container::new(
                column([body.keyed("body"), caption.keyed("caption")])
                    .gap(f64::from(theme.space(Space::Md)))
                    .build(),
            )
            .background(theme.color(ColorRole::Surface))
            .keyed("panel")
            .padding(theme.space(Space::Lg))
            .build(),
            row([
                column([ui
                    .control(|action| {
                        CheckBoxView::themed(
                            theme,
                            "显示详细说明",
                            families.to_vec(),
                            self.details,
                            action,
                        )
                    })
                    .keyed("show-details")
                    .on_value(Message::SetDetails)
                    .styled(zui::api::layout::LayoutStyle {
                        min_height: Dimension::Length(28.0),
                        ..Default::default()
                    })])
                .gap(12.0)
                .build(),
                ui.control(|action| {
                    RadioGroupView::themed(
                        theme,
                        vec![
                            RadioOption::new(RadioOptionId(1), "自动模式"),
                            RadioOption::new(RadioOptionId(2), "手动模式"),
                        ],
                        families.to_vec(),
                        Some(self.mode),
                        action,
                    )
                })
                .keyed("mode")
                .on(|change| Message::SetMode(change.selected))
                .styled(zui::api::layout::LayoutStyle {
                    width: Dimension::Length(200.0),
                    ..Default::default()
                }),
            ])
            .gap_xy(24.0, 12.0)
            .wrap(true)
            .build(),
            row([
                column([
                    ui.label(format!("设定值：{:.0}%", self.level), TypeRole::Caption),
                    ui.control(|action| SliderView::themed(theme, range, self.level, action))
                        .keyed("level")
                        .on_value(Message::SetLevel)
                        .styled(zui::api::layout::LayoutStyle {
                            height: Dimension::Length(36.0),
                            padding: Edges::all(8.0),
                            ..Default::default()
                        }),
                    stepper,
                    View::new(ProgressBarView::themed(
                        theme,
                        ProgressValue::Determinate(self.level / 100.0),
                    ))
                    .keyed("level-progress"),
                ])
                .gap(8.0)
                .width(Dimension::Length(320.0))
                .build(),
                ui.control(|action| {
                    let mut input =
                        TextInputView::themed(theme, self.input.clone(), families.to_vec(), action);
                    input.placeholder = "输入文字".into();
                    input
                })
                .keyed("input")
                .on_value(Message::SetInput)
                .styled(zui::api::layout::LayoutStyle {
                    width: Dimension::Length(320.0),
                    min_height: Dimension::Length(28.0),
                    ..Default::default()
                }),
            ])
            .gap_xy(24.0, 12.0)
            .wrap(true)
            .build(),
        ])
        .width(Dimension::Percent(1.0))
        .padding(theme.space(Space::Lg))
        .gap(f64::from(theme.space(Space::Lg)))
        .build()
    }
}
