use super::*;

impl Demo {
    pub(super) fn gallery(&self, ui: &Ui<'_, Message>) -> View {
        let theme = ui.theme();
        let current = self.page();
        let navigation = column(Page::ALL.into_iter().map(|page| {
            let selected = current == page;
            ui.control(|action| {
                let label = if selected {
                    format!("▸ {}", page.title())
                } else {
                    page.title().into()
                };
                let mut button = ButtonView::themed(theme, label, self.families.clone(), action);
                if selected {
                    button.style = zui::widgets::ButtonStyle::primary(theme);
                }
                button
            })
            .keyed(format!("nav-{}", page.key()))
            .on(move |_| Message::Navigate(page))
        }))
        .style(|s| {
            s.width = Dimension::Length(168.0);
            s.shrink = 0.0;
            s.gap = Size::new(0.0, 8.0);
            s.padding = Edges::all(12.0);
        })
        .build();
        let content = match current {
            Page::Signals | Page::Bindings => self.reactive.view(),
            Page::Dashboard => ui.map(Message::Dashboard, |ui| {
                if self.light {
                    self.dashboard.view(ui)
                } else {
                    ui.with_theme(&Theme::dashboard(), |ui| self.dashboard.view(ui))
                }
            }),
            Page::Basic => ui.map(Message::Basic, |ui| self.basic.view(ui)),
            Page::Forms => ui.map(Message::Catalog, |ui| self.forms.view(ui)),
            Page::Data => ui.map(Message::DataViews, |ui| self.data.view(ui)),
            Page::Composition => ui.map(Message::Extra, |ui| self.extras.view(ui)),
            Page::Interactions => ui.map(Message::Advanced, |ui| self.interactions.view(ui)),
            Page::Overlays => zui::widgets::ContextMenuRegion {
                action: ActionId(106),
            }
            .build(ui.map(Message::Overlays, |ui| self.overlays.controls(ui))),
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
            .keyed(format!("page-{}", current.key()));
        let header = row([
            ui.heading(format!("ZUI · {}", current.title())).styled(
                zui::api::layout::LayoutStyle {
                    grow: 1.0,
                    ..Default::default()
                },
            ),
            ui.control(|action| {
                ButtonView::themed(
                    theme,
                    if self.light {
                        "深色主题"
                    } else {
                        "浅色主题"
                    },
                    self.families.clone(),
                    action,
                )
            })
            .keyed("toggle-theme")
            .on(|_| Message::ToggleTheme),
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
        let overlay = match current {
            Page::Overlays => self
                .overlays
                .overlay(theme, &self.families)
                .map(|view| view.keyed("popup")),
            Page::Interactions => self
                .interactions
                .overlay(theme, &self.families)
                .map(|view| view.keyed("interactions-overlay")),
            Page::Forms => self
                .forms
                .overlay(theme, &self.families)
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
