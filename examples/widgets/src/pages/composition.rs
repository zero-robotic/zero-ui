//! Application-owned state coordinates independent controls through public actions.
use zui::api::{
    layout::{Dimension, Edges, LayoutStyle, Track},
    view::View,
};
use zui::paint::{ImageLimits, ImageResource, Path};
use zui::theme::TypeRole;
use zui::types::{Color, Extent, Rect, Size};
use zui::ui::Ui;
use zui::widgets::*;

#[derive(Clone)]
pub(crate) struct Extras {
    expanded: bool,
    selection: u64,
    accordion: AccordionExpansion,
    image: ImageResource,
    revision: u64,
    multi: std::collections::BTreeSet<ListItemId>,
}
pub(crate) enum Message {
    Expand(bool),
    Select(u64),
    Accordion(AccordionExpansion),
    Multi(std::collections::BTreeSet<ListItemId>),
}
impl Extras {
    pub fn new() -> Self {
        let mut rgba = Vec::new();
        for y in 0..32 {
            for x in 0..64 {
                rgba.extend_from_slice(if (x / 8 + y / 8) % 2 == 0 {
                    &[30, 210, 240, 255]
                } else {
                    &[230, 130, 40, 255]
                });
            }
        }
        Self {
            expanded: true,
            selection: 1,
            accordion: AccordionExpansion::Single(Some(AccordionId(1))),
            image: ImageResource::from_rgba8(Extent::new(64, 32), rgba, ImageLimits::default())
                .unwrap(),
            revision: 0,
            multi: std::collections::BTreeSet::from([ListItemId(1)]),
        }
    }
    pub fn message(&mut self, m: Message) {
        match m {
            Message::Multi(set) => self.multi = set,
            Message::Expand(value) => self.expanded = value,
            Message::Select(value) => {
                self.selection = value;
                self.revision += 1;
            }
            Message::Accordion(value) => self.accordion = value,
        }
    }
    pub fn view<M: 'static>(&self, ui: &Ui<'_, M>, emit: fn(Message) -> M) -> View {
        let theme = ui.theme();
        let families = ui.font_families();
        let note = "组合控件演示";
        let level = self.selection as f64 * 100.0 / 3.0;
        let selection = self.selection;
        let families_owned = families.to_vec();
        let list_theme = theme.clone();
        let virtual_list = VirtualListView::new(1000, 36.0, move |index| {
            View::new(TextView::themed(
                &list_theme,
                format!("虚拟行 {:04} · 当前方案 {selection}", index + 1),
                families_owned.clone(),
                TypeRole::Body,
            ))
            .keyed(format!("record-{index}"))
        })
        .scroll_to_index(
            (self.selection as usize - 1) * 400,
            ScrollAlignment::Start,
            self.revision,
        )
        .style(|s| {
            s.height = Dimension::Length(180.0);
            s.width = Dimension::Percent(1.0);
        })
        .build();
        let tabs = ui.route(
            |action| {
                TabsView::themed(
                    theme,
                    (1..=3)
                        .map(|n| TabOption::new(TabId(n), format!("方案 {n}")))
                        .collect(),
                    families.to_vec(),
                    Some(TabId(self.selection)),
                    action,
                )
                .build(|id| {
                    ui.text(format!(
                        "页签 {} · 组合说明：{} · 当前设定 {:.0}%",
                        id.0, note, level
                    ))
                })
                .unwrap()
            },
            move |event: &TabChanged| Some(emit(Message::Select(event.selected.0))),
        );
        let mut image = ImageView::new(self.image.clone());
        image.fit = match self.selection {
            1 => ImageFit::Contain,
            2 => ImageFit::Cover,
            _ => ImageFit::Fill,
        };
        let canvas = CanvasView::new(Size::new(240.0, 64.0), move |ctx, p| {
            let r = ctx.content_bounds;
            p.fill(
                Path::rounded_rectangle(r, 12.0).unwrap(),
                Color::rgb(15, 40, 60),
            );
            p.fill_rect(
                Rect::new(
                    r.origin.x + 8.0,
                    r.origin.y + 24.0,
                    (r.size.width - 16.0).max(0.0) * level / 100.0,
                    16.0,
                ),
                Color::rgb(30, 210, 240),
            );
        });
        let multi = ui.route(
            |action| {
                let mut multi = ListBoxView::themed(
                    theme,
                    (1..=8)
                        .map(|i| ListItem::new(ListItemId(i), format!("多选任务 {i}")))
                        .collect(),
                    families.to_vec(),
                    None,
                    action,
                );
                multi.multi_selection = Some(self.multi.clone());
                View::new(multi)
            },
            move |event: &ListMultiSelectionChanged| {
                Some(emit(Message::Multi(event.selected.clone())))
            },
        );
        let expand = move |value| emit(Message::Expand(value));
        let toggle = ui
            .control(|action| {
                ToggleButtonView::themed(
                    theme,
                    "显示详情",
                    families.to_vec(),
                    self.expanded,
                    action,
                )
            })
            .on_value(expand)
            .styled(LayoutStyle {
                padding: Edges::all(10.0),
                ..Default::default()
            });
        let switch = ui
            .control(|action| SwitchView::themed(theme, self.expanded, action))
            .on_value(expand);
        let disclosure = ui.route(
            |action| {
                DisclosureView::themed(
                    theme,
                    "Disclosure · 可从上方开关控制",
                    families.to_vec(),
                    self.expanded,
                    action,
                )
                .build(|| ui.text(format!("详情内容 · 组合说明：{note}")))
            },
            move |event: &DisclosureChanged| Some(expand(event.expanded)),
        );
        let segmented = ui
            .control(|action| {
                SegmentedControlView::themed(
                    theme,
                    (1..=3)
                        .map(|n| SegmentOption::new(SegmentId(n), format!("方案 {n}")))
                        .collect(),
                    families.to_vec(),
                    Some(SegmentId(selection)),
                    action,
                )
            })
            .on(move |event| emit(Message::Select(event.selected.0)));
        let list = ui
            .control(|action| {
                ListBoxView::themed(
                    theme,
                    (1..=3)
                        .map(|n| ListItem::new(ListItemId(n), format!("方案 {n}")))
                        .collect(),
                    families.to_vec(),
                    Some(ListItemId(selection)),
                    action,
                )
            })
            .on(move |event| emit(Message::Select(event.selected.0)))
            .styled(LayoutStyle {
                height: Dimension::Length(120.0),
                ..Default::default()
            });
        let accordion = ui.route(
            |action| {
                AccordionView::themed(
                    theme,
                    vec![
                        AccordionItem::new(AccordionId(1), "Accordion · 状态摘要"),
                        AccordionItem::new(AccordionId(2), "Accordion · 操作提示"),
                    ],
                    families.to_vec(),
                    self.accordion.clone(),
                    action,
                )
                .build(|id| {
                    ui.text(if id.0 == 1 {
                        format!("方案 {} / 设定 {:.0}% / {}", selection, level, note)
                    } else {
                        "鼠标滚轮滚动；Tab 切换焦点；方向键操作选择控件。所有联动由应用状态统一驱动。"
                            .into()
                    })
                })
                .unwrap()
            },
            move |event: &AccordionChanged| Some(emit(Message::Accordion(event.expansion.clone()))),
        );
        column([
            ui.text("ToggleButton / Switch / Disclosure：共享展开状态"),
            row([toggle, switch])
                .gap_xy(16.0, 8.0)
                .build(),
            disclosure,
            ui.text("SegmentedControl / ListBox / Tabs：互相同步，驱动图片模式和虚拟列表定位"),
            segmented,
            list,
            tabs,
            ui.text("Image：方案 1 包含 / 2 覆盖 / 3 拉伸；Canvas 跟随当前方案"),
            grid(
                [Track::Fraction(1.0), Track::Fraction(1.0)],
                [
                    View::new(image).styled(LayoutStyle {
                        width: Dimension::Percent(1.0),
                        height: Dimension::Length(100.0),
                        ..Default::default()
                    }),
                    stack([View::new(canvas), ui.text(format!("Canvas · {:.0}%", level))]).build(),
                ],
            )
            .gap_xy(16.0, 8.0)
            .build(),
            ui.text("VirtualList：1000 行，选择方案定位到第 1 / 401 / 801 行"),
            virtual_list,
            ui.text(format!(
                "ListBox 多选：已选 {} 项；Ctrl/Command 点击切换，Shift 范围选择，Ctrl/Command+A 全选",
                self.multi.len()
            )),
            multi.styled(LayoutStyle {
                height: Dimension::Length(160.0),
                ..Default::default()
            }),
            accordion,
        ])
        .padding(24.0)
        .gap_xy(0.0, 16.0)
        .width(Dimension::Percent(1.0))
        .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_share_selection_and_expansion_state() {
        let mut state = Extras::new();
        for expanded in [false, true, false] {
            state.message(Message::Expand(expanded));
            assert_eq!(state.expanded, expanded);
        }
        state.message(Message::Select(2));
        assert_eq!((state.selection, state.revision), (2, 1));
        state.message(Message::Select(3));
        assert_eq!((state.selection, state.revision), (3, 2));
    }
}
