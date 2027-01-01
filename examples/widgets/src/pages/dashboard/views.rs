use super::*;
impl Demo {
    pub(crate) fn view(&self, ui: &Ui<'_, Message>) -> View {
        let theme = ui.theme();
        let running = ui.field(self.running, Message::Running);
        let mut load = MetricCardView::themed(
            theme,
            "模拟设备负载",
            format!("{:.0}", self.value),
            ui.font_families().to_vec(),
        );
        load.unit = Some("%".into());
        load.change = Some(MetricChange::new(
            if self.running {
                "采样中 · 250 ms"
            } else {
                "已暂停"
            },
            MetricTone::Neutral,
        ));
        load.layout.width = Dimension::Length(220.0);
        load.key = Some("load".into());
        let mut count = MetricCardView::themed(
            theme,
            "保留样本槽位",
            self.history.len().to_string(),
            ui.font_families().to_vec(),
        );
        count.unit = Some(format!("/ {CAPACITY}"));
        count.change = Some(MetricChange::new(
            "有界历史 · 缺测保留断线",
            MetricTone::Neutral,
        ));
        count.layout.width = Dimension::Length(220.0);
        count.key = Some("history".into());
        let mut trend = SparklineView::themed(theme, self.series.clone());
        trend.range = Some(ChartRange::new(0.0, 100.0).expect("fixed increasing range"));
        trend.style.natural_size.height = 96.0;
        let panel = DashboardPanelView::themed(
            theme,
            [
                ui.heading("ZUI · 实时监测演示（模拟数据）")
                    .keyed("heading"),
                row([load.build(), count.build()])
                    .keyed("metrics")
                    .style(|s| {
                        s.wrap = true;
                        s.gap = Size::new(16.0, 16.0);
                    })
                    .build(),
                View::new(trend).keyed("trend"),
                View::new(ProgressBarView::themed(
                    theme,
                    ProgressValue::Determinate(self.value / 100.0),
                )),
                ui.text(format!(
                    "负载偏移 {:+.0}% · 拖动滑块同步指标、进度条与趋势；暂停后仍可手动调整。",
                    self.bias
                )),
                ui.field(self.bias, Message::Bias)
                    .editor(|value, action| {
                        SliderView::themed(
                            theme,
                            NumericRange::new(-20.0, 20.0, 1.0).unwrap(),
                            value,
                            action,
                        )
                    })
                    .keyed("bias")
                    .styled(LayoutStyle {
                        height: Dimension::Length(36.0),
                        ..Default::default()
                    }),
                running
                    .editor(|value, action| SwitchView::themed(theme, value, action))
                    .keyed("running"),
                running
                    .button(
                        if self.running {
                            "暂停采样"
                        } else {
                            "恢复采样"
                        },
                        |v| !v,
                    )
                    .keyed("pause")
                    .styled(LayoutStyle {
                        width: Dimension::Length(140.0),
                        padding: Edges::all(10.0),
                        ..Default::default()
                    }),
            ],
        )
        .build();
        column([panel])
            .padding(20.0)
            .width(Dimension::Percent(1.0))
            .build()
    }
}
