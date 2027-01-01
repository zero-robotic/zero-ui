use zui_core::api::text::*;
use zui_widgets::{edit::EditLimits, rich_edit::*};
fn editor(text: &str) -> RichEditor {
    RichEditor::new(RichText::plain(text), 10, EditLimits::default()).unwrap()
}
fn confirm(editor: &mut RichEditor, request: Option<EditRequest>) -> EditRequest {
    let request = request.unwrap();
    editor
        .acknowledge(request.version, &request.document)
        .unwrap();
    request
}
#[test]
fn typing_groups_and_format_undo_restore_content_style_selection() {
    let mut e = editor("中");
    let request = e.insert("文", EditKind::Typing).unwrap();
    confirm(&mut e, request);
    let request = e.insert("ab", EditKind::Typing).unwrap();
    confirm(&mut e, request);
    e.set_selection(RichSelection {
        anchor: RichSelection::caret(0).anchor,
        focus: RichSelection::caret(6).focus,
    })
    .unwrap();
    let selection = e.selection();
    let request = e
        .format(SpanStyle {
            weight: Some(700),
            ..Default::default()
        })
        .unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().spans().len(), 1);
    let request = e.undo().unwrap();
    confirm(&mut e, request);
    assert_eq!(e.selection(), selection);
    assert!(e.document().spans().is_empty());
    let request = e.undo().unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "中");
    assert_eq!(e.selection(), RichSelection::caret(3));
    let request = e.redo().unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "中文ab");
    let request = e.redo().unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().spans()[0].style.weight, Some(700));
}
#[test]
fn unicode_delete_paste_and_paragraph_transactions_are_atomic() {
    let mut e = editor("中e\u{301}👩‍💻\n下一段");
    assert!(e.set_selection(RichSelection::caret(4)).is_err());
    let end = "中e\u{301}👩‍💻".len();
    e.set_selection(RichSelection::caret(end)).unwrap();
    let request = e.delete(false, false).unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "中e\u{301}\n下一段");
    let request = e.delete(false, false).unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "中\n下一段");
    let request = e.paste(RichText::plain("paste\nmore")).unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "中paste\nmore\n下一段");
    let request = e.undo().unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "中\n下一段");
}
#[test]
fn delayed_ack_during_composition_preserves_display_selection_and_history() {
    let mut e = editor("base");
    let first = e.insert("a", EditKind::Typing).unwrap().unwrap();
    let second = e.insert("b", EditKind::Typing).unwrap().unwrap();
    e.set_preedit("中文", Some((0, 6))).unwrap();
    let display = e.display_document().clone();
    e.acknowledge(first.version, &first.document).unwrap();
    assert_eq!(e.document().text(), "baseab");
    assert_eq!(e.display_document(), &display);
    e.acknowledge(second.version, &second.document).unwrap();
    assert!(e.state().composing);
    assert!(
        e.acknowledge(second.version, &RichText::plain("wrong"))
            .is_err()
    );
    assert!(e.set_preedit("中", Some((1, 3))).is_err());
    assert_eq!(e.display_document(), &display);
    let request = e.commit_preedit("中文").unwrap();
    confirm(&mut e, request);
    assert!(!e.state().composing);
    let request = e.undo().unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "baseab");
    e.set_preedit("输入", Some((6, 6))).unwrap();
    e.replace_external(RichText::plain("replacement"), 99, RichSelection::caret(0))
        .unwrap();
    assert!(!e.state().composing);
    assert!(!e.state().can_undo);
}
#[test]
fn failed_atomic_group_leaves_document_selection_and_history_unchanged() {
    let mut e = editor("中");
    let state = e.state();
    assert!(
        e.transact(
            vec![
                RichEdit::Replace {
                    range: 3..3,
                    inserted: RichText::plain("ok")
                },
                RichEdit::Replace {
                    range: 1..2,
                    inserted: RichText::plain("bad")
                }
            ],
            None,
            EditKind::Other
        )
        .is_err()
    );
    assert_eq!(e.document().text(), "中");
    assert_eq!(e.state(), state);
    let mut e = RichEditor::new(
        RichText::plain("x"),
        0,
        EditLimits {
            max_text_bytes: 4 + std::mem::size_of::<ParagraphStyle>(),
            ..Default::default()
        },
    )
    .unwrap();
    e.set_preedit("y", Some((1, 1))).unwrap_err(); // style storage also counts toward budget
    assert!(e.insert("1234", EditKind::Paste).is_err());
    assert_eq!(e.document().text(), "x");
}

#[test]
fn bounded_pending_queue_recovers_after_ack_and_no_history_mode_still_edits() {
    let mut e = RichEditor::new(
        RichText::plain(""),
        0,
        EditLimits {
            max_history_entries: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let first = e.insert("a", EditKind::Typing).unwrap().unwrap();
    let state = e.state();
    assert!(matches!(
        e.insert("b", EditKind::Typing),
        Err(RichEditError::BudgetExceeded)
    ));
    assert_eq!(e.state(), state);
    e.acknowledge(first.version, &first.document).unwrap();
    assert!(e.insert("b", EditKind::Typing).unwrap().is_some());
    let mut e = RichEditor::new(
        RichText::plain(""),
        0,
        EditLimits {
            max_history_entries: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let request = e.insert("中", EditKind::Typing).unwrap();
    confirm(&mut e, request);
    assert!(!e.state().can_undo);
    assert_eq!(e.document().text(), "中");
}

#[test]
fn multi_operation_transaction_publishes_sequential_maps_and_single_undo() {
    let mut e = editor("first\nsecond");
    let selection = e.selection();
    let request = e
        .transact(
            vec![
                RichEdit::Replace {
                    range: 5..6,
                    inserted: RichText::plain(" "),
                },
                RichEdit::Format {
                    range: 0..12,
                    style: SpanStyle {
                        italic: Some(true),
                        ..Default::default()
                    },
                },
            ],
            None,
            EditKind::Other,
        )
        .unwrap();
    let request = confirm(&mut e, request);
    assert_eq!(request.maps.len(), 2);
    assert!(request.maps[1].preserves_positions);
    assert_eq!(
        request.maps[1]
            .map(RichSelection::caret(4).focus)
            .byte_index,
        4
    );
    assert_eq!(e.document().text(), "first second");
    let request = e.undo().unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "first\nsecond");
    assert_eq!(e.selection(), selection);
    assert!(!e.state().can_undo);
}

#[test]
fn custom_clipboard_roundtrip_preserves_style_and_plain_adapter_falls_back() {
    use std::rc::Rc;
    use zui_core::api::clipboard::*;
    struct Memory(Vec<ClipboardData>);
    impl Clipboard for Memory {
        fn read_text(&mut self, _: usize) -> Result<String, ClipboardError> {
            self.0
                .iter()
                .find(|f| f.mime == PLAIN_TEXT_MIME)
                .map(|f| String::from_utf8(f.bytes.clone()).unwrap())
                .ok_or(ClipboardError::NoText)
        }
        fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
            self.0 = vec![ClipboardData {
                mime: PLAIN_TEXT_MIME.into(),
                bytes: text.as_bytes().into(),
            }];
            Ok(())
        }
        fn read_format(&mut self, mime: &str, limit: usize) -> Result<Vec<u8>, ClipboardError> {
            let bytes = &self
                .0
                .iter()
                .find(|f| f.mime == mime)
                .ok_or(ClipboardError::UnsupportedFormat)?
                .bytes;
            if bytes.len() > limit {
                return Err(ClipboardError::BudgetExceeded);
            }
            Ok(bytes.clone())
        }
        fn write_formats(&mut self, formats: &[ClipboardData]) -> Result<(), ClipboardError> {
            self.0 = formats.to_vec();
            Ok(())
        }
    }
    struct Codec;
    impl RichClipboardCodec for Codec {
        fn formats(&self) -> &[&str] {
            &["application/x-test-bold"]
        }
        fn encode(&self, doc: &RichText) -> Result<Vec<ClipboardData>, ClipboardError> {
            Ok(vec![ClipboardData {
                mime: self.formats()[0].into(),
                bytes: doc.text().as_bytes().into(),
            }])
        }
        fn decode(&self, _: &str, bytes: &[u8]) -> Result<RichText, ClipboardError> {
            let text = std::str::from_utf8(bytes).map_err(|_| ClipboardError::ReadFailed)?;
            RichText::new(
                text,
                vec![StyleSpan {
                    range: 0..text.len(),
                    style: SpanStyle {
                        weight: Some(700),
                        ..Default::default()
                    },
                }],
            )
            .map_err(|_| ClipboardError::ReadFailed)
        }
    }
    let codec = ClipboardCodec(Rc::new(Codec));
    let mut source = editor("中文");
    source
        .set_selection(RichSelection {
            anchor: RichSelection::caret(0).anchor,
            focus: RichSelection::caret(6).focus,
        })
        .unwrap();
    let mut clipboard = Memory(Vec::new());
    source.copy_to(&mut clipboard, Some(&codec)).unwrap();
    assert_eq!(clipboard.0.len(), 2);
    let mut target = editor("");
    let request = target.paste_from(&mut clipboard, Some(&codec)).unwrap();
    confirm(&mut target, request);
    assert_eq!(target.document().text(), "中文");
    assert_eq!(target.document().spans()[0].style.weight, Some(700));
    let request = target.undo().unwrap();
    confirm(&mut target, request);
    assert_eq!(target.document().text(), "");
    clipboard.0.retain(|f| f.mime == PLAIN_TEXT_MIME);
    target.paste_from(&mut clipboard, Some(&codec)).unwrap();
    assert_eq!(target.document().text(), "中文");
    assert!(target.document().spans().is_empty());
}

#[test]
fn paragraph_split_merge_format_and_undo_restore_attributes() {
    let style = ParagraphStyle {
        indent: 20.0,
        space_after: 8.0,
        ..Default::default()
    };
    let doc = RichText::plain("abc\nxyz")
        .with_paragraphs(vec![style.clone(), ParagraphStyle::default()])
        .unwrap();
    let mut e = RichEditor::new(doc.clone(), 0, EditLimits::default()).unwrap();
    e.set_selection(RichSelection::caret(1)).unwrap();
    let request = e.insert("\n", EditKind::Other).unwrap();
    confirm(&mut e, request);
    assert_eq!(
        e.document().paragraph_styles(),
        &[style.clone(), style.clone(), ParagraphStyle::default()]
    );
    let request = e.delete(false, false).unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document(), &doc);
    let request = e
        .transact(
            vec![RichEdit::Paragraph {
                range: 0..3,
                style: ParagraphStyle {
                    hanging: true,
                    indent: 12.0,
                    ..Default::default()
                },
            }],
            None,
            EditKind::Format,
        )
        .unwrap();
    confirm(&mut e, request);
    assert!(e.document().paragraph_styles()[0].hanging);
    let before_undo = e.document().clone();
    let request = e.undo().unwrap().unwrap();
    let applied = before_undo.apply(&request.edits[0]).unwrap().document;
    assert_eq!(
        applied, request.document,
        "application replay matches editor snapshot"
    );
    confirm(&mut e, Some(request));
    assert_eq!(e.document(), &doc);
}

#[test]
fn inline_objects_shift_delete_copy_and_undo_with_text() {
    let image = zui_render::paint::ImageResource::from_rgba8(
        zui_render::types::Extent::new(1, 1),
        vec![255, 0, 0, 255],
        Default::default(),
    )
    .unwrap();
    let object = InlineObject {
        byte_index: 1,
        image,
        size: zui_render::types::Size::new(30.0, 20.0),
        baseline: 16.0,
    };
    assert!(
        RichText::plain("a\u{fffc}\u{301}")
            .with_objects(vec![object.clone()])
            .is_err()
    );
    let doc = RichText::plain("a\u{fffc}b")
        .with_objects(vec![object])
        .unwrap();
    let mut e = RichEditor::new(doc.clone(), 0, EditLimits::default()).unwrap();
    e.set_selection(RichSelection::caret(4)).unwrap();
    let request = e.delete(false, false).unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().text(), "ab");
    assert!(e.document().objects().is_empty());
    let request = e.undo().unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document(), &doc);
    e.set_selection(RichSelection::caret(0)).unwrap();
    let request = e.insert("中文", EditKind::Typing).unwrap();
    confirm(&mut e, request);
    assert_eq!(e.document().objects()[0].byte_index, 7);
    e.set_selection(RichSelection {
        anchor: RichSelection::caret(7).anchor,
        focus: RichSelection::caret(10).focus,
    })
    .unwrap();
    let copied = e.selected_document().unwrap();
    assert_eq!(copied.text(), "\u{fffc}");
    assert_eq!(copied.objects()[0].byte_index, 0);
}
