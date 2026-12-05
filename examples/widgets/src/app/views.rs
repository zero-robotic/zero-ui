use super::*;

impl Demo {
    pub(super) fn gallery(&self) -> View {
        let theme = self.theme();
        let navigation = column(Page::ALL.into_iter().enumerate().map(|(i, page)| {
            let mut button = ButtonView::themed(
                &theme,
                if self.page == page {
                    format!("▸ {}", page.title())
                } else {
                    page.title().into()
                },
                self.families.clone(),
                ActionId(900 + i as u64),
            );
            if self.page == page {
                button.style = zui::widgets::ButtonStyle::primary(&theme);
            }
            View::new(button).keyed(format!("nav-{}", page.key()))
        }))
        .style(|s| {
            s.width = Dimension::Length(168.0);
            s.shrink = 0.0;
            s.gap = Size::new(0.0, 8.0);
            s.padding = Edges::all(12.0);
        })
        .build();
        let content = match self.page {
            Page::Bindings => self.bindings.view(),
            Page::Dashboard => self.dashboard.view(),
            Page::Basic => self.basic.view(&theme, &self.families),
            Page::Forms => self.forms.view(&theme, &self.families),
            Page::Data => self.data.view(&theme, &self.families),
            Page::Composition => self.extras.view(&theme, &self.families),
            Page::Interactions => self.interactions.view(&theme, &self.families),
            Page::Overlays => zui::widgets::ContextMenuRegion {
                action: ActionId(106),
            }
            .build(
                self.overlays
                    .controls(&theme, &self.families, self.overlays.level),
            ),
        };
        let scroll = zui::widgets::ScrollView::vertical(content)
            .style(|s| {
                s.grow = 1.0;
                s.basis = Dimension::Length(0.0);
                s.min_width = Dimension::Length(0.0);
                s.min_height = Dimension::Length(0.0);
                s.height = Dimension::Percent(1.0);
            })
            .build()
            .keyed(format!("page-{}", self.page.key()));
        let header = row([
            View::new(TextView::themed(
                &theme,
                format!("ZUI · {}", self.page.title()),
                self.families.clone(),
                TypeRole::Heading,
            ))
            .styled(zui::api::layout::LayoutStyle {
                grow: 1.0,
                ..Default::default()
            }),
            View::new(ButtonView::themed(
                &theme,
                if self.light {
                    "深色主题"
                } else {
                    "浅色主题"
                },
                self.families.clone(),
                ActionId(1),
            ))
            .keyed("toggle-theme"),
        ])
        .style(|s| {
            s.padding = Edges::all(12.0);
            s.shrink = 0.0;
        })
        .build();
        let base = column([
            header,
            row([navigation, scroll])
                .style(|s| {
                    s.grow = 1.0;
                    s.basis = Dimension::Length(0.0);
                    s.min_height = Dimension::Length(0.0);
                    s.width = Dimension::Percent(1.0);
                })
                .build(),
        ])
        .style(|s| {
            s.width = Dimension::Percent(1.0);
            s.height = Dimension::Percent(1.0);
        })
        .build();
        let mut layers = vec![base.keyed("base")];
        let overlay = match self.page {
            Page::Overlays => self
                .overlays
                .overlay(&theme, &self.families, self.overlays.level)
                .map(|view| view.keyed("popup")),
            Page::Interactions => self
                .interactions
                .overlay(&theme, &self.families)
                .map(|view| view.keyed("interactions-overlay")),
            Page::Forms => self
                .forms
                .overlay(&theme, &self.families)
                .map(|view| view.keyed("forms-overlay")),
            _ => None,
        };
        layers.extend(overlay);
        zui::widgets::stack(layers)
            .style(|s| {
                s.width = Dimension::Percent(1.0);
                s.height = Dimension::Percent(1.0);
            })
            .build()
    }
}
