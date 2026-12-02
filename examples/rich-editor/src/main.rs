use rich_editor::MarkdownModel;
use std::{error::Error, time::Duration};
use zui_api::{
    action::{ActionEvent, ActionId},
    layout::{Dimension, Edges},
    view::View,
};
use zui_app::{Backend, ViewAction, ViewApplication, WidgetHost};
use zui_platform::{WindowConfig, WindowEvent, WindowMetrics};
use zui_theme::{Theme, TypeRole};
use zui_types::Size;
use zui_widgets::{RichTextInputEvent, RichTextInputView, TextView, column};

struct Editor {
    model: MarkdownModel,
    families: Vec<String>,
    status: String,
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
            View::new(editor).styled(zui_api::layout::LayoutStyle {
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
    fn update(&mut self, _: WindowEvent, _: WindowMetrics, _: Duration) -> ViewAction {
        ViewAction::default()
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let backend = Backend::from_args(&mut args)?;
    let mut text = zui_text::ParleyText::with_system_fonts(Default::default());
    let families = text.resolve_families(&[])?;
    let model = MarkdownModel::parse("普通中文 **粗体文字**、*斜体文字* 和 `inline code`。\n跨段落选择、粘贴和撤销。Emoji 👩‍💻 与组合字符 é。\n请在此输入中文，并尝试缩窄窗口、滚动和撤销。").map_err(|e| format!("{e:?}"))?;
    let code_families = text.resolve_families(&["Menlo", "Consolas", "DejaVu Sans Mono"])?;
    let spans = model
        .document
        .spans()
        .iter()
        .cloned()
        .map(|mut span| {
            if span.style.families.is_some() {
                span.style.families = Some(code_families.clone());
            }
            span
        })
        .collect();
    let model = MarkdownModel::from_document(
        zui_api::text::RichText::new(model.document.text(), spans).map_err(|e| format!("{e:?}"))?,
        0,
    );
    let host = WidgetHost::new(
        Editor {
            model,
            families,
            status: "点击编辑区开始编辑".into(),
        },
        zui_layout::TaffyLayout::default(),
        text,
        Default::default(),
    )?
    .with_clipboard(zui_app::clipboard::NativeClipboard::default());
    zui_app::run(
        WindowConfig {
            title: "ZUI · Rich editor".into(),
            size: Size::new(900.0, 650.0),
            ..Default::default()
        },
        backend,
        host,
    )?;
    Ok(())
}
