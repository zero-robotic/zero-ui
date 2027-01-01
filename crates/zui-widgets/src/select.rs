//! Controlled non-editable dropdown. Mount its popup at the root overlay stack.
use crate::theme::Theme;
use crate::{
    ButtonView, ListBox, ListBoxView, ListItem, ListItemId, ListSelectionChanged, PopupPlacement,
    PopupView, action_button::ActionButtonView,
};
use alloc::{string::String, vec::Vec};
use zui_core::api::{
    action::{ActionId, WidgetAction},
    event::*,
    layout::{Edges, LayoutStyle},
    view::{View, ViewSpec},
    widget::*,
};
use zui_render::types::{Rect, Size};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectEvent {
    Open,
    Selected(ListItemId),
}
#[derive(Clone)]
pub struct SelectView {
    pub list: ListBoxView,
    pub button: ButtonView,
    pub placeholder: String,
}
impl SelectView {
    pub fn themed(
        theme: &Theme,
        items: Vec<ListItem>,
        selected: Option<ListItemId>,
        families: Vec<String>,
        action: ActionId,
    ) -> Self {
        let mut list = ListBoxView::themed(theme, items, families.clone(), selected, action);
        list.activation_only = true;
        Self {
            list,
            button: ButtonView::themed(theme, "", families, action),
            placeholder: "请选择".into(),
        }
    }
    pub fn build(&self) -> View {
        let mut button = self.button.clone();
        button.disabled |= self.list.disabled;
        button.label = self
            .list
            .selected
            .and_then(|id| self.list.items.iter().find(|i| i.id == id))
            .map_or_else(|| self.placeholder.clone(), |i| i.label.clone());
        button.trailing_icon = Some(crate::Icon::builtin(crate::IconKind::ChevronDown));
        View::new(ActionButtonView {
            button,
            payload: SelectEvent::Open,
        })
        .styled(LayoutStyle {
            padding: Edges::all(if self.button.style.metrics.min_height > 0 {
                0.0
            } else {
                10.0
            }),
            ..Default::default()
        })
    }
    pub fn popup(&self, anchor: Rect, height: f64, dismiss: ActionId) -> View {
        PopupView::new(
            PopupPlacement::Anchor(anchor),
            Size::new(anchor.size.width.max(160.0), height),
            dismiss,
        )
        .build(
            crate::Container::new(View::new(SelectList(self.list.clone())))
                .background(self.list.style.normal.background)
                .border(self.button.style.border)
                .radius(self.button.style.metrics.panel_radius)
                .style(|s| {
                    if self.button.style.metrics.min_height > 0 {
                        s.padding = Edges::all(6.0);
                    }
                })
                .build(),
        )
    }
}
#[derive(Clone)]
struct SelectList(ListBoxView);
struct SelectListWidget(ListBox);
impl ViewSpec for SelectList {
    type Widget = SelectListWidget;
    fn build(&self) -> Self::Widget {
        SelectListWidget(self.0.build())
    }
    fn update(&self, w: &mut Self::Widget) -> Invalidation {
        self.0.update(&mut w.0)
    }
}
impl Widget for SelectListWidget {
    crate::widget_forward::forward_widget_basics!(0);

    fn event(&mut self, c: EventContext, e: &WidgetEvent) -> EventResponse {
        let mut r = self.0.event(c, e);
        for a in &mut r.actions {
            if let Some(change) = a.payload::<ListSelectionChanged>() {
                *a = WidgetAction::new(a.id, SelectEvent::Selected(change.selected));
            }
        }
        r
    }
}
