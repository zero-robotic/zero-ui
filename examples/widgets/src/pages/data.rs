use std::collections::BTreeSet;
use zui::api::{
    layout::{Dimension, Edges},
    view::View,
};
use zui::theme::TypeRole;
use zui::ui::Ui;
use zui::widgets::*;
#[derive(Clone)]
pub struct State {
    expanded: BTreeSet<TreeItemId>,
    selected: u64,
    sort: Option<TableSort>,
    ratio: f64,
    note: String,
}
impl Default for State {
    fn default() -> Self {
        Self {
            expanded: BTreeSet::from([TreeItemId(0)]),
            selected: 1,
            sort: None,
            ratio: 0.3,
            note: "设备运行正常\n在这里记录巡检结果，可换行、撤销和粘贴。".into(),
        }
    }
}
pub enum Message {
    Tree(TreeEvent),
    Table(TableEvent),
    Split(f64),
    Note(String),
}
impl State {
    pub fn apply(&mut self, m: Message) {
        match m {
            Message::Tree(TreeEvent::Selected(id)) => {
                if id.0 > 0 {
                    self.selected = id.0;
                }
            }
            Message::Tree(TreeEvent::Expansion { id, expanded }) => {
                if expanded {
                    self.expanded.insert(id);
                } else {
                    self.expanded.remove(&id);
                }
            }
            Message::Table(TableEvent::Selected(id)) => {
                self.selected = id.0;
                self.expanded.insert(TreeItemId(0));
            }
            Message::Table(TableEvent::SortRequested(sort)) => self.sort = Some(sort),
            Message::Split(ratio) => self.ratio = ratio,
            Message::Note(note) => self.note = note,
        }
    }
    pub fn view<M: 'static>(&self, ui: &Ui<'_, M>, emit: fn(Message) -> M) -> View {
        let theme = ui.theme();
        let f = ui.font_families();
        let mut group = TreeItem::new(TreeItemId(0), "设备分组");
        group.children = (1..=3)
            .map(|id| TreeItem::new(TreeItemId(id), format!("设备 {id}")))
            .collect();
        let tree = ui.route(
            |action| {
                let mut tree = TreeView::themed(
                    theme,
                    vec![group],
                    f.to_vec(),
                    Some(TreeItemId(self.selected)),
                    action,
                );
                tree.expanded = self.expanded.clone();
                tree.build().unwrap()
            },
            move |event: &TreeEvent| Some(emit(Message::Tree(*event))),
        );
        let mut rows: Vec<_> = (1..=3)
            .map(|id| {
                TableRow::new(
                    TableRowId(id),
                    vec![
                        format!("设备 {id}"),
                        format!("{}%", id * 25),
                        "运行中".into(),
                    ],
                )
            })
            .collect();
        if let Some(sort) = self.sort {
            rows.sort_by_key(|r| r.cells[sort.column.0 as usize].clone());
            if sort.direction == SortDirection::Descending {
                rows.reverse();
            }
        }
        let table = ui.route(
            |action| {
                let mut table = TableView::themed(
                    theme,
                    vec![
                        TableColumn::new(TableColumnId(0), "名称", 140.0),
                        TableColumn::new(TableColumnId(1), "负载", 100.0),
                        TableColumn::new(TableColumnId(2), "状态", 120.0),
                    ],
                    rows,
                    f.to_vec(),
                    action,
                );
                table.selected = Some(TableRowId(self.selected));
                table.sort = self.sort;
                table.build().unwrap()
            },
            move |event: &TableEvent| Some(emit(Message::Table(*event))),
        );
        let mut split = ui.route(
            |action| {
                SplitterView::themed(theme, self.ratio, SplitAxis::Horizontal, action)
                    .build(tree, table)
            },
            move |event: &SplitterChanged| Some(emit(Message::Split(event.ratio))),
        );
        split.style.width = Dimension::Percent(1.0);
        split.style.height = Dimension::Length(230.0);
        let note = ui
            .control(|action| {
                let mut note = TextAreaView::themed(theme, self.note.clone(), f.to_vec(), action);
                note.editor.placeholder = "输入多行巡检记录".into();
                note
            })
            .on_value(move |note| emit(Message::Note(note)));
        column([
            ui.text("数据视图：树与表格共享设备选择；表头排序；拖动分栏"),
            split,
            ui.label(
                format!(
                    "当前设备 {} · 分栏 {:.0}% · 记录 {} 字",
                    self.selected,
                    self.ratio * 100.0,
                    self.note.chars().count()
                ),
                TypeRole::Caption,
            ),
            note.styled(zui::api::layout::LayoutStyle {
                width: Dimension::Percent(1.0),
                height: Dimension::Length(130.0),
                padding: Edges::all(8.0),
                ..Default::default()
            }),
        ])
        .gap_xy(0.0, 10.0)
        .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, time::Duration};
    use zui::{
        app::Application,
        desktop::{Desktop, DesktopHost},
        platform::{InputEvent, PointerButton, WindowEvent, WindowMetrics},
        types::{Extent, Point},
    };

    #[test]
    fn table_header_and_reordered_row_deliver_typed_messages() {
        let mut host = Desktop::application(State::default())
            .font(Arc::from(
                include_bytes!("../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
            ))
            .unwrap()
            .update(State::apply)
            .view(|state, ui| state.view(ui, |message| message))
            .host()
            .unwrap();
        let metrics = WindowMetrics {
            extent: Extent::new(1100, 800),
            scale: 1.0,
            occluded: false,
        };
        let mut scene = zui::paint::Scene::new();
        host.draw_frame(&mut scene, metrics, Duration::ZERO)
            .unwrap();
        let find = |tree: zui::app::ViewContext<'_>, key: &str| {
            let key = key.into();
            let mut pending = vec![tree.root()];
            while let Some(node) = pending.pop() {
                if tree.key(node).unwrap() == Some(&key) {
                    return node;
                }
                pending.extend_from_slice(tree.children(node).unwrap());
            }
            panic!("missing node {key:?}");
        };
        let table = host.view_context();
        let header = table.children(find(table, "header")).unwrap()[0];
        let row = find(table, "row-3");
        let click = |host: &mut dyn Application, point| {
            for input in [
                InputEvent::PointerMoved(point),
                InputEvent::PointerButton {
                    button: PointerButton::Primary,
                    pressed: true,
                    position: Some(point),
                },
                InputEvent::PointerButton {
                    button: PointerButton::Primary,
                    pressed: false,
                    position: Some(point),
                },
            ] {
                host.update(WindowEvent::Input(input), metrics, Duration::ZERO)
                    .unwrap();
            }
        };
        let point = |tree: zui::app::ViewContext<'_>, node| {
            let bounds = tree.presented_bounds(node).unwrap();
            Point::new(bounds.origin.x + 8.0, bounds.origin.y + 8.0)
        };
        let original = point(host.view_context(), row);
        for direction in [SortDirection::Ascending, SortDirection::Descending] {
            let target = point(host.view_context(), header);
            click(&mut host, target);
            assert_eq!(host.model().state().sort.unwrap().direction, direction);
            host.draw_frame(&mut scene, metrics, Duration::ZERO)
                .unwrap();
        }
        assert_eq!(find(host.view_context(), "row-3"), row);
        let target = point(host.view_context(), row);
        assert!(target.y < original.y);
        click(&mut host, target);
        assert_eq!(host.model().state().selected, 3);
    }

    #[test]
    fn tree_table_sort_split_and_note_share_application_state() {
        let mut state = State::default();
        state.apply(Message::Tree(TreeEvent::Selected(TreeItemId(3))));
        assert_eq!(state.selected, 3);
        state.apply(Message::Tree(TreeEvent::Expansion {
            id: TreeItemId(0),
            expanded: false,
        }));
        assert!(state.expanded.is_empty());
        state.apply(Message::Table(TableEvent::Selected(TableRowId(2))));
        assert_eq!(state.selected, 2);
        assert!(state.expanded.contains(&TreeItemId(0)));
        state.apply(Message::Table(TableEvent::SortRequested(TableSort {
            column: TableColumnId(1),
            direction: SortDirection::Descending,
        })));
        assert_eq!(state.sort.unwrap().direction, SortDirection::Descending);
        state.apply(Message::Split(0.65));
        assert_eq!(state.ratio, 0.65);
        state.apply(Message::Note("第一行\n第二行".into()));
        assert_eq!(state.note.lines().count(), 2);
    }
}
