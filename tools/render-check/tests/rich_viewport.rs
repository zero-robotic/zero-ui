use std::sync::Arc;
use zui_core::api::text::*;
use zui_desktop::text::ParleyText;
use zui_render::types::{Point, Size};
use zui_widgets::rich_viewport::RichViewport;

fn service() -> (ParleyText, TextStyle) {
    let mut text = ParleyText::default();
    let families = text
        .register_font(Arc::from(
            include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    (
        text,
        TextStyle {
            families,
            font_size: 18.0,
            line_height: 1.4,
            align: TextAlign::Start,
        },
    )
}

#[test]
fn ten_thousand_paragraphs_only_shape_visible_content_and_local_edits() {
    let (mut text, style) = service();
    let mut source = RichText::plain(
        (0..10_000)
            .map(|i| format!("paragraph {i} 中文\n"))
            .collect::<String>(),
    );
    let mut viewport = RichViewport::default();
    let size = Size::new(300.0, 120.0);
    let (layout, offset) = viewport
        .prepare(
            &mut text,
            &source,
            &style,
            size,
            0.0,
            RichSelection::caret(0),
            false,
        )
        .unwrap();
    assert_eq!(viewport.stats().paragraphs, 10_001);
    assert!(viewport.stats().shaped < 12, "{:?}", viewport.stats());
    assert!(viewport.stats().resident_layouts < 12);
    let hidden = source.text().find("paragraph 5000").unwrap();
    assert_eq!(
        layout
            .interactive
            .geometry
            .caret(RichSelection::caret(hidden).focus, 1.0)
            .unwrap_err(),
        TextGeometryError::UnpreparedPosition
    );
    let shaped = text.paragraph_cache_stats().shaped;
    source = source
        .apply(&RichEdit::Replace {
            range: 0..0,
            inserted: RichText::plain("X"),
        })
        .unwrap()
        .document;
    viewport
        .prepare(
            &mut text,
            &source,
            &style,
            size,
            offset,
            RichSelection::caret(1),
            false,
        )
        .unwrap();
    assert_eq!(viewport.stats().shaped, 1);
    assert_eq!(text.paragraph_cache_stats().shaped, shaped + 1);
}

#[test]
fn reflow_and_preceding_edit_keep_the_visible_text_anchor() {
    let (mut text, style) = service();
    let mut source = RichText::plain(
        (0..300)
            .map(|i| {
                format!(
                    "paragraph {i} with enough words to wrap across multiple visual lines 中文\n"
                )
            })
            .collect::<String>(),
    );
    let mut viewport = RichViewport::default();
    let size = Size::new(280.0, 130.0);
    let (layout, offset) = viewport
        .prepare(
            &mut text,
            &source,
            &style,
            size,
            2000.0,
            RichSelection::caret(0),
            false,
        )
        .unwrap();
    let anchor = layout
        .interactive
        .geometry
        .cursor_at(Point::new(0.0, offset + 0.01))
        .unwrap();
    let relative = layout
        .interactive
        .geometry
        .caret(anchor, 1.0)
        .unwrap()
        .origin
        .y
        - offset;
    let (layout, offset) = viewport
        .prepare(
            &mut text,
            &source,
            &style,
            Size::new(190.0, 130.0),
            offset,
            RichSelection::caret(0),
            false,
        )
        .unwrap();
    assert!(
        (layout
            .interactive
            .geometry
            .caret(anchor, 1.0)
            .unwrap()
            .origin
            .y
            - offset
            - relative)
            .abs()
            < 0.1
    );
    source = source
        .apply(&RichEdit::Replace {
            range: 0..0,
            inserted: RichText::plain("new paragraph\n"),
        })
        .unwrap()
        .document;
    let mapped = TextPosition {
        byte_index: anchor.byte_index + "new paragraph\n".len(),
        ..anchor
    };
    let (layout, offset) = viewport
        .prepare(
            &mut text,
            &source,
            &style,
            Size::new(190.0, 130.0),
            offset,
            RichSelection::caret(0),
            false,
        )
        .unwrap();
    assert!(
        (layout
            .interactive
            .geometry
            .caret(mapped, 1.0)
            .unwrap()
            .origin
            .y
            - offset
            - relative)
            .abs()
            < 0.1
    );
}

#[test]
fn crlf_keeps_global_indices_without_an_extra_visual_line() {
    let (mut text, style) = service();
    let source = RichText::plain("中文\r\nnext\r\n");
    let full = text
        .layout_rich(RichTextRequest {
            text: &source,
            style: &style,
            width: TextWidth::AtMost(300.0),
        })
        .unwrap();
    let (visible, _) = RichViewport::default()
        .prepare(
            &mut text,
            &source,
            &style,
            Size::new(300.0, 300.0),
            0.0,
            RichSelection::caret(0),
            false,
        )
        .unwrap();
    assert_eq!(
        visible.interactive.layout.lines.len(),
        full.interactive.layout.lines.len()
    );
    assert_eq!(
        visible.interactive.layout.size.height,
        full.interactive.layout.size.height
    );
    for byte in [0, 3, 6, 8, 12, 14] {
        let p = RichSelection::caret(byte).focus;
        assert_eq!(
            visible.interactive.geometry.caret(p, 1.0).unwrap(),
            full.interactive.geometry.caret(p, 1.0).unwrap()
        );
    }
}
