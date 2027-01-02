use zui::prelude::EditField;
use zui::{
    api::{
        layout::{Dimension, Edges},
        view::View,
    },
    theme::{ColorRole, Space, TypeRole},
    ui::Ui,
    widgets::*,
};
pub(crate) enum Message {
    Details(CheckState),
    Mode(RadioOptionId),
    Level(f64),
    Input(String),
}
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
    pub(crate) fn apply(&mut self, message: Message) {
        match message {
            Message::Details(v) => self.details = v,
            Message::Mode(v) => self.mode = v,
            Message::Level(v) => self.level = v,
            Message::Input(v) => self.input = v,
        }
    }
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
        let level = ui.binding(self.level, Message::Level);
        let stepper = level
            .try_editor(|value, id| {
                let mut spec = StepperView::themed(theme, families.to_vec(), value, range, id);
                spec.display = Some(format!("{value:.0}%"));
                spec
            })
            .expect("model level remains within the shared range")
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
                    .on_value(Message::Details)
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
                .on(|change| Message::Mode(change.selected))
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
                    ui.slider(&level, range)
                        .keyed("level")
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
                ui.text_input(&ui.binding(self.input.clone(), Message::Input), "输入文字")
                    .keyed("input")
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
