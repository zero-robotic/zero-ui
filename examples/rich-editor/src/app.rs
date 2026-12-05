use rich_editor::MarkdownModel;
use std::time::Duration;
use zui::api::{
    action::{ActionEvent, ActionId},
    layout::{Dimension, Edges},
    view::View,
};
use zui::app::{ViewAction, ViewApplication};
use zui::platform::{WindowEvent, WindowMetrics};
use zui::theme::{Theme, TypeRole};
use zui::types::Size;

use zui::widgets::{RichTextInputEvent, RichTextInputView, TextView, column};

pub(crate) struct Editor {
    pub model: MarkdownModel,
    pub families: Vec<String>,
    pub status: String,
    pub smoke: Option<Duration>,
    pub deadline: Option<Duration>,
}
impl ViewApplication for Editor {
    type Message = RichTextInputEvent;
    fn view(&self) -> View {
        let theme = Theme::desktop_dark();
        let label = |text: String| {
            View::new(TextView::themed(
                &theme,
                text,
                self.families.clone(),
                TypeRole::Body,
            ))
        };
        let mut editor = RichTextInputView::themed(
            &theme,
            self.model.document.clone(),
            self.families.clone(),
            ActionId(1),
        );
        editor.version = self.model.version;
        editor.visible_lines = 10;
        column([
            label(
                "富文本 / Markdown 映射示例 · 选中文本后 Cmd/Ctrl+B、I；支持撤销与中文输入".into(),
            ),
            View::new(editor).styled(zui::api::layout::LayoutStyle {
                width: Dimension::Percent(1.0),
                ..Default::default()
            }),
            label(self.status.clone()),
            label(format!(
                "应用保存的 Markdown（演示非嵌套粗体、斜体、代码）：\n{}",
                self.model.source
            )),
        ])
        .style(|s| {
            s.padding = Edges::all(20.0);
            s.gap = Size::new(0.0, 12.0);
        })
        .build()
    }
    fn map_action(&self, action: &ActionEvent) -> Option<Self::Message> {
        action.action.payload::<RichTextInputEvent>().cloned()
    }
    fn message(&mut self, event: Self::Message) -> ViewAction {
        match event {
            RichTextInputEvent::Edit(request) => match self.model.accept(&request) {
                Ok(()) => self.status = format!("已确认版本 {}", self.model.version),
                Err(error) => self.status = error.into(),
            },
            RichTextInputEvent::State(state) => {
                self.status = format!(
                    "版本 {} · 显示位置 {} · 源码位置 {:?} · 组合输入 {}",
                    state.version,
                    state.selection.focus.byte_index,
                    self.model.source_position(state.selection.focus),
                    state.composing
                );
            }
            RichTextInputEvent::Rejected(error) => self.status = format!("编辑失败：{error:?}"),
        }
        ViewAction::rebuild()
    }
    fn update(&mut self, event: WindowEvent, _: WindowMetrics, elapsed: Duration) -> ViewAction {
        if event == WindowEvent::CloseRequested
            || self.deadline.is_some_and(|deadline| elapsed >= deadline)
        {
            return ViewAction::exit();
        }
        if event == WindowEvent::Resumed {
            self.deadline = self.smoke.map(|duration| elapsed + duration);
            return ViewAction {
                window: zui::platform::WindowAction {
                    wake_at: self.deadline,
                    ..Default::default()
                },
                ..Default::default()
            };
        }
        ViewAction::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_close_and_smoke_deadline_exit_without_changing_document() {
        let mut editor = Editor {
            model: MarkdownModel::parse("**原始内容**").unwrap(),
            families: Vec::new(),
            status: String::new(),
            smoke: Some(Duration::from_millis(1600)),
            deadline: None,
        };
        let metrics = WindowMetrics {
            extent: zui::types::Extent::new(900, 650),
            scale: 1.0,
            occluded: false,
        };
        let action = editor.update(WindowEvent::Resumed, metrics, Duration::from_secs(5));
        assert_eq!(action.window.wake_at, Some(Duration::from_millis(6600)));
        assert!(
            !editor
                .update(WindowEvent::Wake, metrics, Duration::from_secs(6))
                .window
                .exit
        );
        assert!(
            editor
                .update(WindowEvent::Wake, metrics, Duration::from_millis(6600))
                .window
                .exit
        );
        assert_eq!(editor.model.version, 0);
        assert_eq!(editor.model.source, "**原始内容**");
        editor.smoke = None;
        editor.deadline = None;
        assert!(
            editor
                .update(WindowEvent::CloseRequested, metrics, Duration::ZERO)
                .window
                .exit
        );
    }
}
