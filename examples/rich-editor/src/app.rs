use rich_editor::MarkdownModel;
use std::time::Duration;
use zui::api::{
    layout::{Dimension, Edges},
    view::View,
};
use zui::platform::{WindowEvent, WindowMetrics};
use zui::types::Size;
use zui::{app::ViewAction, ui::Ui};

use zui::widgets::{RichTextInputEvent, RichTextInputView, column};

pub(crate) struct Editor {
    pub model: MarkdownModel,
    pub status: String,
    pub smoke: Option<Duration>,
    pub deadline: Option<Duration>,
}
impl Editor {
    pub fn view(&self, ui: &Ui<'_, RichTextInputEvent>) -> View {
        let editor = ui
            .control(|id| {
                let mut editor = RichTextInputView::themed(
                    ui.theme(),
                    self.model.document.clone(),
                    ui.font_families().to_vec(),
                    id,
                );
                editor.version = self.model.version;
                editor.visible_lines = 10;
                editor
            })
            .on(Clone::clone);
        column([
            ui.text("富文本 / Markdown 映射示例 · 选中文本后 Cmd/Ctrl+B、I；支持撤销与中文输入"),
            editor.styled(zui::api::layout::LayoutStyle {
                width: Dimension::Percent(1.0),
                ..Default::default()
            }),
            ui.text(self.status.clone()),
            ui.text(format!(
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
    pub fn message(&mut self, event: RichTextInputEvent) {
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
    }
    pub fn update(
        &mut self,
        event: WindowEvent,
        _: WindowMetrics,
        elapsed: Duration,
    ) -> ViewAction {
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
    fn typed_editor_input_reaches_the_markdown_model() {
        use zui::{
            app::Application,
            desktop::{DesktopHost, MessageApplication},
            platform::{InputEvent, Key, KeyInput},
            prelude::{Desktop, Theme},
        };
        let mut desktop = Desktop::default();
        let families = desktop
            .register_font(std::sync::Arc::from(
                include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
            ))
            .unwrap();
        let editor = Editor {
            model: MarkdownModel::parse("").unwrap(),
            status: String::new(),
            smoke: None,
            deadline: None,
        };
        let app = MessageApplication::new(
            editor,
            Theme::desktop_dark(),
            families,
            Editor::message,
            Editor::view,
        );
        let mut host = desktop.host(app).unwrap();
        let metrics = WindowMetrics {
            extent: zui::types::Extent::new(900, 650),
            scale: 1.0,
            occluded: false,
        };
        for (key, text) in [
            (Key::Tab, None),
            (Key::Character("a".into()), Some("a".into())),
        ] {
            host.update(
                WindowEvent::Input(InputEvent::Key(KeyInput {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                    text,
                })),
                metrics,
                Duration::ZERO,
            )
            .unwrap();
        }
        let model = &host.model().state().model;
        assert_eq!(model.source, "a");
        assert_eq!(model.version, 1);
    }

    #[test]
    fn window_close_and_smoke_deadline_exit_without_changing_document() {
        let mut editor = Editor {
            model: MarkdownModel::parse("**原始内容**").unwrap(),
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
