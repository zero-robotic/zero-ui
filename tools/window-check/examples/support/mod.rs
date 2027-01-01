use std::time::Duration;
use zui_core::api::{
    layout::{Dimension, Track},
    view::View,
};
use zui_desktop::app::{ViewAction, ViewApplication};
use zui_render::platform::{InputEvent, WindowEvent, WindowMetrics};
use zui_render::types::{Color, Point};
use zui_widgets::theme::{Theme, TypeRole};
use zui_widgets::{TextView, VirtualListView, column, grid, stack};

pub(crate) struct Model {
    pub(crate) kind: &'static str,
    pub(crate) value: u64,
    pub(crate) families: Vec<String>,
}
impl Model {
    fn label(&self, i: u64, theme: &Theme) -> View {
        let changes = match self.kind {
            "local_text" | "local_text_scoped" | "burst32" => i == 0,
            "two_labels_root" | "two_labels_scoped" => i == 0 || i == 119,
            _ => false,
        };
        let value = if changes { self.value } else { i };
        let mut label = TextView::themed(
            theme,
            format!("T{i:03}: {value:05}"),
            self.families.clone(),
            TypeRole::Caption,
        );
        if (i == 0 && self.kind == "color") || self.kind == "full_damage" {
            label.color = if self.value.is_multiple_of(2) {
                Color::WHITE
            } else {
                Color::rgb(0, 220, 240)
            };
        }
        View::new(label)
            .keyed(i)
            .styled(zui_core::api::layout::LayoutStyle {
                width: Dimension::Length(100.0),
                height: Dimension::Length(28.0),
                ..Default::default()
            })
    }
}
impl ViewApplication for Model {
    type Message = ();
    fn view_update(
        &self,
        tree: &zui_desktop::app::ViewContext<'_>,
    ) -> zui_desktop::app::ViewUpdate {
        if self.kind == "two_labels_scoped" {
            let grid = tree.children(tree.root()).unwrap()[0];
            let labels = tree.children(grid).unwrap();
            return zui_desktop::app::ViewUpdate::Subtrees(
                [0, 119]
                    .into_iter()
                    .map(|i| (labels[i], self.label(i as u64, &Theme::dark())))
                    .collect(),
            );
        }
        if self.kind == "local_text_scoped" {
            let grid = tree.children(tree.root()).unwrap()[0];
            let root = tree.children(grid).unwrap()[0];
            zui_desktop::app::ViewUpdate::Subtree {
                root,
                view: self.label(0, &Theme::dark()),
            }
        } else {
            zui_desktop::app::ViewUpdate::Root(self.view())
        }
    }
    fn view(&self) -> View {
        let theme = Theme::dark();
        let labels = (0..120).map(|i| self.label(i, &theme));
        let body = grid([Track::Length(100.0); 8], labels)
            .keyed("grid")
            .build();
        let mut children = vec![body];
        if self.kind == "popup" && !self.value.is_multiple_of(2) {
            children.push(
                column([View::new(TextView::themed(
                    &theme,
                    "Popup",
                    self.families.clone(),
                    TypeRole::Body,
                ))])
                .keyed("popup")
                .background(Color::rgb(60, 60, 60))
                .style(|s| {
                    s.width = Dimension::Length(240.0);
                    s.height = Dimension::Length(80.0);
                })
                .build(),
            );
        }
        if self.kind == "virtual_idle" {
            let families = self.families.clone();
            children = vec![
                VirtualListView::new(10_000, 28.0, move |i| {
                    View::new(TextView::themed(
                        &theme,
                        format!("Row {i}"),
                        families.clone(),
                        TypeRole::Caption,
                    ))
                    .keyed(i as u64)
                })
                .style(|s| {
                    s.width = Dimension::Length(300.0);
                    s.height = Dimension::Length(420.0);
                })
                .build(),
            ];
        }
        stack(children)
            .style(|s| {
                s.width = Dimension::Length(800.0);
                s.height = Dimension::Length(480.0);
            })
            .build()
    }
    fn update(&mut self, e: WindowEvent, _: WindowMetrics, _: Duration) -> ViewAction {
        if e == WindowEvent::Wake && !matches!(self.kind, "virtual_idle" | "pointer32") {
            self.value += 1;
            ViewAction::rebuild()
        } else {
            ViewAction::default()
        }
    }
}
pub(crate) fn percentile(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * q) as usize]
}

pub(crate) fn events(kind: &str) -> Vec<WindowEvent> {
    if kind == "pointer32" {
        (0..32)
            .map(|i| {
                WindowEvent::Input(InputEvent::PointerMoved(Point::new(i as f64 * 5.0, 470.0)))
            })
            .collect()
    } else {
        vec![WindowEvent::Wake; if kind == "burst32" { 32 } else { 1 }]
    }
}
