mod app;
use app::Editor;
use rich_editor::MarkdownModel;
use std::{error::Error, time::Duration};
use zui::prelude::*;
use zui::render::Renderer;
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let renderer = Renderer::from_args(&mut args)?;
    let mut smoke = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke-ms" => {
                smoke = Some(Duration::from_millis(
                    args.next().ok_or("missing duration")?.parse()?,
                ))
            }
            _ => return Err(format!("unknown option: {arg}").into()),
        }
    }
    let mut desktop = Desktop::default();
    let families = desktop.resolve_families(&[])?;
    let model = MarkdownModel::parse("普通中文 **粗体文字**、*斜体文字* 和 `inline code`。\n跨段落选择、粘贴和撤销。Emoji 👩‍💻 与组合字符 é。\n请在此输入中文，并尝试缩窄窗口、滚动和撤销。").map_err(|e| format!("{e:?}"))?;
    let code_families = desktop.resolve_families(&["Menlo", "Consolas", "DejaVu Sans Mono"])?;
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
        zui::api::text::RichText::new(model.document.text(), spans)
            .map_err(|e| format!("{e:?}"))?,
        0,
    );
    desktop.run(
        WindowConfig {
            title: "ZUI · Rich editor".into(),
            size: Size::new(900.0, 650.0),
            ..Default::default()
        },
        &renderer,
        zui::desktop::MessageApplication::new(
            Editor {
                model,
                status: "点击编辑区开始编辑".into(),
                smoke,
                deadline: None,
            },
            zui::theme::Theme::desktop_dark(),
            families,
            Editor::message,
            Editor::view,
        )
        .on_window_event(Editor::update),
    )?;
    Ok(())
}
