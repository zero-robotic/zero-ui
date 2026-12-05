use rich_editor::MarkdownModel;
use zui::api::text::*;
use zui::widgets::rich_edit::{EditKind, RichEditor};

#[test]
fn hidden_markers_have_two_source_edges_and_utf8_positions() {
    let model = MarkdownModel::parse("中文 **bold** *斜体* `code`").unwrap();
    assert_eq!(model.document.text(), "中文 bold 斜体 code");
    assert_eq!(model.source, "中文 **bold** *斜体* `code`");
    let mut p = RichSelection::caret("中文 ".len()).focus;
    assert_eq!(model.source_position(p), Some("中文 **".len()));
    p.affinity = TextAffinity::Upstream;
    assert_eq!(model.source_position(p), Some("中文 ".len()));
    p.byte_index = 1;
    assert_eq!(model.source_position(p), None);
}

#[test]
fn application_replays_edits_and_acknowledges_without_resetting_history_or_ime() {
    let mut model = MarkdownModel::parse("普通 **粗体**\n第二段").unwrap();
    let original = model.document.clone();
    let mut editor = RichEditor::new(original.clone(), 0, Default::default()).unwrap();
    editor
        .set_selection(RichSelection::caret("普通 粗".len()))
        .unwrap();
    let request = editor.insert("中文", EditKind::Typing).unwrap().unwrap();
    editor.set_preedit("ni", Some((2, 2))).unwrap();
    let display = editor.display_document().clone();
    model.accept(&request).unwrap();
    editor.acknowledge(model.version, &model.document).unwrap();
    assert_eq!(editor.display_document(), &display);
    assert!(model.source.contains("**粗中文体**"));
    assert!(model.accept(&request).is_err());
    editor.cancel_preedit();
    let undo = editor.undo().unwrap().unwrap();
    model.accept(&undo).unwrap();
    editor.acknowledge(model.version, &model.document).unwrap();
    assert_eq!(model.document, original);
    let redo = editor.redo().unwrap().unwrap();
    model.accept(&redo).unwrap();
    editor.acknowledge(model.version, &model.document).unwrap();
    assert_eq!(model.document, request.document);
}

#[test]
fn cross_paragraph_paste_and_format_roundtrip_through_application_model() {
    let mut model = MarkdownModel::parse("plain **bold**\nnext").unwrap();
    let mut editor = RichEditor::new(model.document.clone(), 0, Default::default()).unwrap();
    editor
        .set_selection(RichSelection {
            anchor: RichSelection::caret(3).focus,
            focus: RichSelection::caret(13).focus,
        })
        .unwrap();
    let paste = editor
        .paste(RichText::plain("中文👩‍💻\nnew"))
        .unwrap()
        .unwrap();
    model.accept(&paste).unwrap();
    editor.acknowledge(model.version, &model.document).unwrap();
    editor
        .set_selection(RichSelection {
            anchor: RichSelection::caret(0).focus,
            focus: RichSelection::caret(3).focus,
        })
        .unwrap();
    let format = editor
        .format(SpanStyle {
            italic: Some(true),
            ..Default::default()
        })
        .unwrap()
        .unwrap();
    model.accept(&format).unwrap();
    assert!(model.source.starts_with("*pla*"));
    assert_eq!(model.document, format.document);
}
