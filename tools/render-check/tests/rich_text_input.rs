use std::sync::Arc;
use zui_core::api::{
    action::ActionId,
    event::*,
    layout::{Dimension, LayoutStyle},
    text::*,
    view::View,
    widget::Invalidation,
};
use zui_core::tree::Tree;
use zui_desktop::text::ParleyText;
use zui_render::types::Size;
use zui_widgets::theme::Theme;
use zui_widgets::{RichTextInput, RichTextInputEvent, RichTextInputView};
struct Fixture {
    tree: Tree,
    text: ParleyText,
    view: RichTextInputView,
    width: f32,
}
impl Fixture {
    fn new() -> Self {
        let mut text = ParleyText::default();
        let families = text
            .register_font(Arc::from(
                include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
            ))
            .unwrap();
        let document = RichText::new(
            "第一段 bold\n第二段\n第三段\n第四段",
            vec![StyleSpan {
                range: 10..14,
                style: SpanStyle {
                    weight: Some(700),
                    font_size: Some(28.0),
                    ..Default::default()
                },
            }],
        )
        .unwrap();
        let mut view = RichTextInputView::themed(&Theme::dark(), document, families, ActionId(1));
        view.style.padding_x = 0;
        view.style.padding_y = 0;
        let tree = Tree::from_view(description(&view, 240.0), Default::default()).unwrap();
        let mut f = Self {
            tree,
            text,
            view,
            width: 240.0,
        };
        f.prepare();
        f.input(key(Key::Tab, false, false));
        f
    }
    fn prepare(&mut self) {
        self.tree
            .layout_with_text(
                &mut zui_desktop::layout::TaffyLayout::default(),
                &mut self.text,
                Size::new(300.0, 120.0),
            )
            .unwrap();
    }
    fn input(&mut self, event: InputEvent) -> zui_core::tree::DispatchResult {
        self.prepare();
        let r = self.tree.dispatch_input(event).unwrap();
        self.prepare();
        r
    }
    fn update(&mut self) {
        self.tree
            .reconcile(description(&self.view, self.width))
            .unwrap();
        self.prepare();
    }
    fn state(&mut self) -> (RichText, zui_widgets::rich_edit::EditorState, f64) {
        let mut result = None;
        self.tree
            .update_widget::<RichTextInput>(self.tree.root(), Invalidation::None, |w| {
                let e = w.editor().unwrap();
                result = Some((e.document().clone(), e.state(), w.vertical_scroll()));
                assert!(w.sync_error().is_none());
            })
            .unwrap();
        result.unwrap()
    }
}
fn description(view: &RichTextInputView, width: f32) -> View {
    View::new(view.clone()).keyed("rich").styled(LayoutStyle {
        width: Dimension::Length(width),
        height: Dimension::Length(70.0),
        ..Default::default()
    })
}
fn key(key: Key, control: bool, shift: bool) -> InputEvent {
    InputEvent::Key(KeyInput {
        key,
        pressed: true,
        repeat: false,
        text: None,
        modifiers: Modifiers {
            control,
            shift,
            ..Default::default()
        },
    })
}
fn typed(text: &str) -> InputEvent {
    InputEvent::Key(KeyInput {
        key: Key::Character(text.into()),
        pressed: true,
        repeat: false,
        text: Some(text.into()),
        modifiers: Default::default(),
    })
}
#[test]
fn composing_survives_ack_resize_scroll_and_candidate_tracks_geometry() {
    let mut f = Fixture::new();
    let result = f.input(typed("a"));
    let request = result
        .actions
        .iter()
        .find_map(|a| match a.action.payload::<RichTextInputEvent>() {
            Some(RichTextInputEvent::Edit(r)) => Some(r.clone()),
            _ => None,
        })
        .unwrap();
    f.input(InputEvent::ImePreedit {
        text: "中文输入".into(),
        cursor: Some((12, 12)),
    });
    let before = f.tree.text_input().unwrap().unwrap();
    assert!(f.state().1.composing);
    f.view.document = request.document;
    f.view.version = request.version;
    f.width = 120.0;
    f.update();
    let after = f.tree.text_input().unwrap().unwrap();
    assert_eq!(before.generation, after.generation);
    assert!(f.state().1.composing);
    f.input(InputEvent::Scroll(ScrollDelta::Pixels { x: 0.0, y: 12.0 }));
    assert!(f.state().1.composing);
    f.input(InputEvent::ImeCommit("中文输入".into()));
    assert!(!f.state().1.composing);
    assert!(f.state().0.text().ends_with("a中文输入"));
}
#[test]
fn cross_paragraph_replace_and_undo_restore_styles_and_selection() {
    let mut f = Fixture::new();
    let original = f.state().0;
    f.input(key(Key::Character("a".into()), true, false));
    let selected = f.state().1.selection;
    f.input(typed("替换👩‍💻"));
    assert_eq!(f.state().0.text(), "替换👩‍💻");
    f.input(key(Key::Backspace, false, false));
    assert_eq!(f.state().0.text(), "替换");
    f.input(key(Key::Character("z".into()), true, false));
    f.input(key(Key::Character("z".into()), true, false));
    assert_eq!(f.state().0, original);
    assert_eq!(f.state().1.selection, selected);
}

fn render_verify(renderer: &mut impl zui_render::renderer::OffscreenRenderer) {
    let mut f = Fixture::new();
    f.input(key(Key::Home, true, false));
    f.input(key(Key::Character("a".into()), true, false));
    let scene = f.tree.scene().unwrap();
    for scale in [1.0, 2.0] {
        let pixels = renderer
            .render(
                &scene,
                zui_render::renderer::Frame {
                    extent: zui_render::types::Extent::new(
                        (300.0 * scale) as u32,
                        (120.0 * scale) as u32,
                    ),
                    scale,
                    background: zui_render::types::Color::BLACK,
                },
            )
            .unwrap();
        for color in [f.view.style.foreground, f.view.style.selection] {
            assert!(
                pixels
                    .pixels()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[..3] == [color.r, color.g, color.b])
            );
        }
        let offset = (90.0 * scale) as usize * pixels.stride() + (290.0 * scale) as usize * 4;
        assert_eq!(&pixels.pixels()[offset..offset + 4], &[0, 0, 0, 255]);
    }
}
#[cfg(feature = "cpu")]
#[test]
fn rich_selection_and_glyphs_cpu() {
    render_verify(&mut zui_render_vello::CpuRenderer::default());
}
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a real GPU adapter"]
fn rich_selection_and_glyphs_gpu() {
    render_verify(
        &mut pollster::block_on(zui_render_vello::GpuRenderer::new(Default::default())).unwrap(),
    );
}

#[test]
fn pointer_drag_selects_across_styles_and_keyboard_extends_across_lines() {
    let mut f = Fixture::new();
    f.input(key(Key::Home, true, false));
    f.input(InputEvent::PointerButton {
        button: PointerButton::Primary,
        pressed: true,
        position: Some(zui_render::types::Point::new(1.0, 10.0)),
    });
    f.input(InputEvent::PointerMoved(zui_render::types::Point::new(
        90.0, 50.0,
    )));
    f.input(InputEvent::PointerButton {
        button: PointerButton::Primary,
        pressed: false,
        position: Some(zui_render::types::Point::new(90.0, 50.0)),
    });
    let selected = f.state().1.selection;
    assert_eq!(selected.anchor.byte_index, 0);
    assert!(selected.focus.byte_index > "第一段 bold\n".len());
    f.input(key(Key::End, true, true));
    let end = f.state();
    assert_eq!(end.1.selection.anchor.byte_index, 0);
    assert_eq!(end.1.selection.focus.byte_index, end.0.text().len());
}

fn synthesis_verify(renderer: &mut impl zui_render::renderer::OffscreenRenderer) {
    let mut f = Fixture::new();
    let document = RichText::new(
        "Italic 中文",
        vec![StyleSpan {
            range: 0.."Italic 中文".len(),
            style: SpanStyle {
                italic: Some(true),
                font_size: Some(32.0),
                ..Default::default()
            },
        }],
    )
    .unwrap();
    let rich = f
        .text
        .layout_rich(RichTextRequest {
            text: &document,
            style: &f.view.text_style,
            width: TextWidth::Unbounded,
        })
        .unwrap();
    assert!(
        rich.interactive
            .layout
            .runs
            .iter()
            .any(|r| r.synthesis.skew < 0.0)
    );
    let frame = zui_render::renderer::Frame {
        extent: zui_render::types::Extent::new(260, 100),
        scale: 1.0,
        background: zui_render::types::Color::BLACK,
    };
    let mut outputs = Vec::new();
    for mode in 0..3 {
        let mut scene = zui_render::paint::Scene::new();
        for run in &rich.interactive.layout.runs {
            let mut run = run.clone();
            if mode == 0 {
                run.synthesis = Default::default();
            }
            if mode == 2 {
                run.synthesis.embolden = 0.8;
            }
            scene.painter().glyphs(run, zui_render::types::Color::WHITE);
        }
        let pixels = renderer.render(&scene, frame).unwrap();
        assert!(pixels.pixels().as_chunks::<4>().0.iter().any(|p| p[0] > 0));
        outputs.push(pixels.pixels().to_vec());
    }
    assert_ne!(outputs[0], outputs[1], "italic must change glyph outlines");
    assert_ne!(
        outputs[1], outputs[2],
        "synthetic weight must change glyph outlines"
    );
}
#[cfg(feature = "cpu")]
#[test]
fn synthesis_cpu() {
    synthesis_verify(&mut zui_render_vello::CpuRenderer::default());
}
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a real GPU adapter"]
fn synthesis_gpu() {
    synthesis_verify(
        &mut pollster::block_on(zui_render_vello::GpuRenderer::new(Default::default())).unwrap(),
    );
}

fn inline_image_verify(renderer: &mut impl zui_render::renderer::OffscreenRenderer) {
    let mut f = Fixture::new();
    let image = zui_render::paint::ImageResource::from_rgba8(
        zui_render::types::Extent::new(1, 1),
        vec![0, 200, 100, 255],
        Default::default(),
    )
    .unwrap();
    f.view.document = RichText::plain("图\u{fffc}文")
        .with_objects(vec![InlineObject {
            byte_index: 3,
            image,
            size: Size::new(48.0, 32.0),
            baseline: 24.0,
        }])
        .unwrap();
    f.view.session += 1;
    f.update();
    f.input(key(Key::Character("a".into()), true, false));
    let scene = f.tree.scene().unwrap();
    let pixels = renderer
        .render(
            &scene,
            zui_render::renderer::Frame {
                extent: zui_render::types::Extent::new(300, 120),
                scale: 1.0,
                background: zui_render::types::Color::BLACK,
            },
        )
        .unwrap();
    assert!(
        pixels
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [0, 200, 100])
    );
    let outline = f.view.style.caret;
    assert!(
        pixels
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [outline.r, outline.g, outline.b])
    );
    f.input(key(Key::Backspace, false, false));
    assert!(f.state().0.objects().is_empty());
    f.input(key(Key::Character("z".into()), true, false));
    assert_eq!(f.state().0.objects().len(), 1);
}
#[cfg(feature = "cpu")]
#[test]
fn inline_image_cpu() {
    inline_image_verify(&mut zui_render_vello::CpuRenderer::default());
}
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a real GPU adapter"]
fn inline_image_gpu() {
    inline_image_verify(
        &mut pollster::block_on(zui_render_vello::GpuRenderer::new(Default::default())).unwrap(),
    );
}
