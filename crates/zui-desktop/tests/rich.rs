#![cfg(feature = "text")]
use std::sync::Arc;
use zui_core::api::text::*;
use zui_desktop::text::ParleyText;
use zui_render::types::Color;

#[test]
fn mixed_spans_share_wrapping_and_interaction_geometry() {
    let mut service = ParleyText::default();
    let families = service
        .register_font(Arc::from(
            include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let style = TextStyle {
        families,
        font_size: 18.0,
        line_height: 1.4,
        align: TextAlign::Start,
    };
    let content = "普通 中文强调 e\u{301}\n第二段 text";
    let rich = RichText::new(
        content,
        vec![StyleSpan {
            range: "普通 ".len().."普通 中文强调".len(),
            style: SpanStyle {
                weight: Some(700),
                italic: Some(true),
                font_size: Some(28.0),
                foreground: Some(Color::rgb(220, 40, 40)),
                background: Some(Color::rgb(40, 40, 40)),
                underline: Some(true),
                strikethrough: Some(true),
                ..Default::default()
            },
        }],
    )
    .unwrap();
    let result = service
        .layout_rich(RichTextRequest {
            text: &rich,
            style: &style,
            width: TextWidth::AtMost(120.0),
        })
        .unwrap();
    assert!(result.interactive.layout.lines.len() >= 3);
    assert_eq!(
        result.foregrounds.len(),
        result.interactive.layout.runs.len()
    );
    assert!(result.foregrounds.iter().any(Option::is_some));
    assert!(!result.backgrounds.is_empty());
    assert!(!result.decorations.is_empty());
    assert!(
        result
            .interactive
            .layout
            .runs
            .iter()
            .any(|run| run.font_size == 28.0)
    );
    assert!(
        result
            .interactive
            .layout
            .runs
            .iter()
            .any(|run| run.synthesis.skew < 0.0)
    );
    let geometry = &result.interactive.geometry;
    let start = TextPosition {
        byte_index: 0,
        affinity: TextAffinity::Downstream,
    };
    let end = TextPosition {
        byte_index: content.len(),
        affinity: TextAffinity::Upstream,
    };
    assert!(geometry.selection_rects(start, end).unwrap().len() >= 3);
    let caret = geometry.caret(end, 1.0).unwrap();
    assert!(caret.origin.y > 0.0);
    let hit = geometry
        .cursor_at(zui_render::types::Point::new(
            caret.origin.x,
            caret.origin.y + caret.size.height / 2.0,
        ))
        .unwrap();
    assert_eq!(hit.byte_index, content.len());
    let inside_combining = content.find('e').unwrap() + 1;
    assert!(
        geometry
            .caret(
                TextPosition {
                    byte_index: inside_combining,
                    affinity: TextAffinity::Downstream
                },
                1.0
            )
            .is_err()
    );
}

#[test]
fn paragraph_attributes_move_glyphs_and_geometry_and_local_edits_reuse_shaping() {
    let mut service = ParleyText::default();
    let families = service
        .register_font(Arc::from(
            include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let base = TextStyle {
        families,
        font_size: 18.0,
        line_height: 1.2,
        align: TextAlign::Start,
    };
    let first = "first paragraph wrapping words words words";
    let text = format!("{first}\n第二段\nthird");
    let styles = vec![
        ParagraphStyle {
            indent: 24.0,
            space_before: 7.0,
            space_after: 11.0,
            ..Default::default()
        },
        ParagraphStyle {
            align: Some(TextAlign::End),
            line_height: Some(2.0),
            ..Default::default()
        },
        ParagraphStyle {
            hanging: true,
            indent: 12.0,
            ..Default::default()
        },
    ];
    let doc = RichText::plain(text).with_paragraphs(styles).unwrap();
    let layout = |service: &mut ParleyText, doc: &RichText| {
        service
            .layout_rich(RichTextRequest {
                text: doc,
                style: &base,
                width: TextWidth::AtMost(130.0),
            })
            .unwrap()
    };
    let result = layout(&mut service, &doc);
    let at = |i| TextPosition {
        byte_index: i,
        affinity: TextAffinity::Downstream,
    };
    let caret = result.interactive.geometry.caret(at(0), 1.0).unwrap();
    assert!(caret.origin.x >= 23.9);
    let mut no_spacing = doc.paragraph_styles().to_vec();
    no_spacing[0].space_before = 0.0;
    let unspaced = layout(
        &mut service,
        &doc.clone().with_paragraphs(no_spacing).unwrap(),
    );
    let original_y = unspaced
        .interactive
        .geometry
        .caret(at(0), 1.0)
        .unwrap()
        .origin
        .y;
    assert!((caret.origin.y - original_y - 7.0).abs() < 0.01);
    let next = result
        .interactive
        .geometry
        .caret(at(first.len() + 1), 1.0)
        .unwrap();
    assert!(next.origin.x > 20.0 && next.origin.y > caret.origin.y + 11.0);
    let hanging = RichText::plain(first)
        .with_paragraphs(vec![ParagraphStyle {
            indent: 24.0,
            hanging: true,
            ..Default::default()
        }])
        .unwrap();
    let hanging_layout = layout(&mut service, &hanging);
    let hg = &hanging_layout.interactive.geometry;
    assert!(hg.caret(at(0), 1.0).unwrap().origin.x.abs() < 0.01);
    let second_start = hanging_layout.interactive.layout.lines[1].text_range.start;
    assert!(hg.caret(at(second_start), 1.0).unwrap().origin.x >= 23.9);
    let before = service.paragraph_cache_stats();
    let changed = doc
        .apply(&RichEdit::Replace {
            range: first.len() + 1..first.len() + 7,
            inserted: RichText::plain("更新"),
        })
        .unwrap()
        .document;
    let result = layout(&mut service, &changed);
    let after = service.paragraph_cache_stats();
    assert_eq!(after.shaped - before.shaped, 1);
    assert_eq!(after.hits - before.hits, 2);
    assert!(
        result
            .interactive
            .geometry
            .selection_rects(at(0), at(changed.text().len()))
            .unwrap()
            .len()
            >= 3
    );
}

#[test]
fn paragraph_boundaries_crlf_and_trailing_empty_line_remain_grapheme_safe() {
    let mut service = ParleyText::default();
    let families = service
        .register_font(Arc::from(
            include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let style = TextStyle {
        families,
        font_size: 18.0,
        line_height: 1.2,
        align: TextAlign::Start,
    };
    let doc = RichText::plain("a\r\nb\n");
    let rich = service
        .layout_rich(RichTextRequest {
            text: &doc,
            style: &style,
            width: TextWidth::AtMost(160.0),
        })
        .unwrap();
    let g = &rich.interactive.geometry;
    let p = |i| TextPosition {
        byte_index: i,
        affinity: TextAffinity::Downstream,
    };
    assert!(g.caret(p(2), 1.0).is_err());
    assert!(g.caret(p(5), 1.0).unwrap().origin.y > g.caret(p(3), 1.0).unwrap().origin.y);
    let mut cursor = p(0);
    for _ in 0..10 {
        cursor = g.move_visual(cursor, VisualDirection::Right).unwrap();
        assert_ne!(cursor.byte_index, 2);
    }
    assert_eq!(cursor.byte_index, 5);
}

#[test]
fn inline_image_shares_baseline_and_has_atomic_hits_carets_and_selection() {
    let mut service = ParleyText::default();
    let families = service
        .register_font(Arc::from(
            include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let style = TextStyle {
        families,
        font_size: 20.0,
        line_height: 1.5,
        align: TextAlign::Start,
    };
    let image = zui_render::paint::ImageResource::from_rgba8(
        zui_render::types::Extent::new(1, 1),
        vec![255, 0, 0, 255],
        Default::default(),
    )
    .unwrap();
    let text = "前\u{fffc}后\n段落";
    let doc = RichText::plain(text)
        .with_objects(vec![InlineObject {
            byte_index: 3,
            image,
            size: zui_render::types::Size::new(48.0, 32.0),
            baseline: 24.0,
        }])
        .unwrap();
    let rich = service
        .layout_rich(RichTextRequest {
            text: &doc,
            style: &style,
            width: TextWidth::AtMost(200.0),
        })
        .unwrap();
    assert_eq!(rich.objects.len(), 1);
    let rect = rich.objects[0].rect;
    assert_eq!(rect.size, zui_render::types::Size::new(48.0, 32.0));
    assert!(
        (rect.origin.y + 24.0 - f64::from(rich.interactive.layout.lines[0].baseline)).abs() < 0.01
    );
    let g = &rich.interactive.geometry;
    let left = g
        .cursor_at(zui_render::types::Point::new(
            rect.origin.x + 1.0,
            rect.origin.y + 16.0,
        ))
        .unwrap();
    let right = g
        .cursor_at(zui_render::types::Point::new(
            rect.origin.x + 47.0,
            rect.origin.y + 16.0,
        ))
        .unwrap();
    assert_eq!(left.byte_index, 3);
    assert_eq!(right.byte_index, 6);
    assert!((g.caret(left, 1.0).unwrap().origin.x - rect.origin.x).abs() < 0.01);
    assert!((g.caret(right, 1.0).unwrap().origin.x - rect.origin.x - 48.0).abs() < 0.01);
    assert_eq!(
        g.move_visual(left, VisualDirection::Right)
            .unwrap()
            .byte_index,
        6
    );
    assert_eq!(
        g.move_visual(right, VisualDirection::Left)
            .unwrap()
            .byte_index,
        3
    );
    assert!(g.selection_rects(left, right).unwrap().contains(&rect));
    let sliced = doc.slice(3..6).unwrap();
    assert_eq!(sliced.objects()[0].byte_index, 0);
}

#[test]
fn adjacent_objects_and_rtl_objects_keep_distinct_visual_edges() {
    let mut service = ParleyText::default();
    let families = service
        .register_font(Arc::from(
            include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let style = TextStyle {
        families,
        font_size: 18.0,
        line_height: 1.5,
        align: TextAlign::Start,
    };
    let image = zui_render::paint::ImageResource::from_rgba8(
        zui_render::types::Extent::new(1, 1),
        vec![255, 0, 0, 255],
        Default::default(),
    )
    .unwrap();
    for (text, indices, rtl) in [
        ("\u{fffc}\u{fffc}", vec![0, 3], false),
        ("אב\u{fffc}גד", vec![4], true),
    ] {
        let objects = indices
            .iter()
            .map(|i| InlineObject {
                byte_index: *i,
                image: image.clone(),
                size: zui_render::types::Size::new(36.0, 24.0),
                baseline: 20.0,
            })
            .collect();
        let doc = RichText::plain(text).with_objects(objects).unwrap();
        let rich = service
            .layout_rich(RichTextRequest {
                text: &doc,
                style: &style,
                width: TextWidth::AtMost(200.0),
            })
            .unwrap();
        for object in &rich.objects {
            let g = &rich.interactive.geometry;
            let rect = object.rect;
            let l = g
                .cursor_at(zui_render::types::Point::new(
                    rect.origin.x + 1.0,
                    rect.origin.y + 12.0,
                ))
                .unwrap();
            let r = g
                .cursor_at(zui_render::types::Point::new(
                    rect.origin.x + 35.0,
                    rect.origin.y + 12.0,
                ))
                .unwrap();
            assert_eq!(
                l.byte_index,
                object.object.byte_index + if rtl { 3 } else { 0 }
            );
            assert_eq!(
                r.byte_index,
                object.object.byte_index + if rtl { 0 } else { 3 }
            );
            assert!((g.caret(l, 1.0).unwrap().origin.x - rect.origin.x).abs() < 0.01);
            assert!((g.caret(r, 1.0).unwrap().origin.x - rect.origin.x - 36.0).abs() < 0.01);
        }
    }
}
