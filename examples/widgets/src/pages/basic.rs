use zui::{
    api::{
        action::ActionId,
        layout::{Dimension, Edges},
        view::View,
    },
    theme::{ColorRole, Space, Theme, TypeRole},
    types::Size,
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
    pub(crate) fn view(&self, theme: &Theme, families: &[String]) -> View {
        let mut title = TextView::themed(theme, "基础控件", families.to_vec(), TypeRole::Heading);
        title.color = theme.color(ColorRole::Accent);
        let body = TextView::themed(
            theme,
            "Slider / Stepper 共享数值并同步进度条；Tab 切换焦点。",
            families.to_vec(),
            TypeRole::Body,
        );
        let caption = TextView::themed(
            theme,
            if self.details == CheckState::Checked {
                if self.mode == RadioOptionId(1) {
                    "运行模式：自动 · View → 布局与排版 → CPU / GPU"
                } else {
                    "运行模式：手动 · View → 布局与排版 → CPU / GPU"
                }
            } else {
                "详细说明已关闭"
            },
            families.to_vec(),
            TypeRole::Caption,
        );
        let mut stepper = StepperView::themed(
            theme,
            families.to_vec(),
            self.level,
            NumericRange::new(0.0, 100.0, 5.0).expect("constant range"),
            ActionId(6),
        );
        stepper.display = Some(format!("{:.0}%", self.level));
        stepper.key = Some("level-stepper".into());
        column([
            View::new(title).keyed("title"),
            Container::new(
                column([
                    View::new(body).keyed("body"),
                    View::new(caption).keyed("caption"),
                ])
                .style(|s| s.gap = Size::new(0.0, theme.space(Space::Md) as f64))
                .build(),
            )
            .background(theme.color(ColorRole::Surface))
            .keyed("panel")
            .style(|s| s.padding = Edges::all(theme.space(Space::Lg)))
            .build(),
            row([
                column([View::new(CheckBoxView::themed(
                    theme,
                    "显示详细说明",
                    families.to_vec(),
                    self.details,
                    ActionId(2),
                ))
                .keyed("show-details")
                .styled(zui::api::layout::LayoutStyle {
                    min_height: Dimension::Length(28.0),
                    ..Default::default()
                })])
                .style(|s| s.gap = Size::new(0.0, 12.0))
                .build(),
                View::new(RadioGroupView::themed(
                    theme,
                    vec![
                        RadioOption::new(RadioOptionId(1), "自动模式"),
                        RadioOption::new(RadioOptionId(2), "手动模式"),
                    ],
                    families.to_vec(),
                    Some(self.mode),
                    ActionId(3),
                ))
                .keyed("mode")
                .styled(zui::api::layout::LayoutStyle {
                    width: Dimension::Length(200.0),
                    ..Default::default()
                }),
            ])
            .style(|s| {
                s.gap = Size::new(24.0, 12.0);
                s.wrap = true;
            })
            .build(),
            row([
                column([
                    View::new(TextView::themed(
                        theme,
                        format!("设定值：{:.0}%", self.level),
                        families.to_vec(),
                        TypeRole::Caption,
                    )),
                    View::new(SliderView::themed(
                        theme,
                        NumericRange::new(0.0, 100.0, 5.0).expect("constant range"),
                        self.level,
                        ActionId(4),
                    ))
                    .keyed("level")
                    .styled(zui::api::layout::LayoutStyle {
                        height: Dimension::Length(36.0),
                        padding: Edges::all(8.0),
                        ..Default::default()
                    }),
                    stepper
                        .build()
                        .expect("model level remains within the shared range"),
                    View::new(ProgressBarView::themed(
                        theme,
                        ProgressValue::Determinate(self.level / 100.0),
                    ))
                    .keyed("level-progress"),
                ])
                .style(|s| {
                    s.gap = Size::new(0.0, 8.0);
                    s.width = Dimension::Length(320.0);
                })
                .build(),
                View::new({
                    let mut input = TextInputView::themed(
                        theme,
                        self.input.clone(),
                        families.to_vec(),
                        ActionId(5),
                    );
                    input.placeholder = "输入文字".into();
                    input
                })
                .keyed("input")
                .styled(zui::api::layout::LayoutStyle {
                    width: Dimension::Length(320.0),
                    min_height: Dimension::Length(28.0),
                    ..Default::default()
                }),
            ])
            .style(|s| {
                s.gap = Size::new(24.0, 12.0);
                s.wrap = true;
            })
            .build(),
        ])
        .style(|s| {
            s.width = Dimension::Percent(1.0);
            s.padding = Edges::all(theme.space(Space::Lg));
            s.gap = Size::new(0.0, theme.space(Space::Lg) as f64);
        })
        .build()
    }
}
