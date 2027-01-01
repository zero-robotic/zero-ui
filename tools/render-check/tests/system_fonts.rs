#![cfg(feature = "system-fonts")]

use zui_core::api::text::{TextAlign, TextRequest, TextService, TextStyle, TextWidth};
use zui_desktop::text::{MissingGlyphPolicy, ParleyText};
use zui_render::paint::Scene;
use zui_render::renderer::{Frame, OffscreenRenderer};
use zui_render::types::{Color, Extent};

#[cfg(feature = "cpu")]
#[test]
#[ignore = "requires installed system Latin and Chinese fonts"]
fn system_fallback_fonts_render_after_text_service_is_dropped() {
    let mut text =
        ParleyText::with_system_fonts_and_policy(Default::default(), MissingGlyphPolicy::Reject);
    let style = TextStyle {
        families: text.resolve_families(&[]).unwrap(),
        font_size: 24.0,
        line_height: 1.3,
        align: TextAlign::Start,
    };
    let layout = text
        .layout(TextRequest {
            text: "System fonts 系统中文字体 预设 50%",
            style: &style,
            width: TextWidth::Unbounded,
        })
        .unwrap();
    assert_eq!(layout.missing_glyph_count(), 0);
    drop(text);
    let mut scene = Scene::new();
    layout.paint(&mut scene.painter(), Color::WHITE);
    let frame = Frame {
        extent: Extent::new(640, 80),
        scale: 1.0,
        background: Color::BLACK,
    };
    let pixels = zui_render_vello::CpuRenderer::default()
        .render(&scene, frame)
        .unwrap();
    assert!(
        pixels
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] > 0)
    );
}

// The source text is deliberately only the failing character: ordinary Latin
// ink must not make this test pass when the emoji itself was silently skipped.
fn emoji_scene() -> Scene {
    let mut text = ParleyText::with_system_fonts_and_policy(
        zui_desktop::text::TextLimits {
            max_font_bytes: 0,
            ..Default::default()
        },
        MissingGlyphPolicy::Reject,
    );
    let style = TextStyle {
        families: text.resolve_families(&[]).unwrap(),
        font_size: 48.0,
        line_height: 1.3,
        align: TextAlign::Start,
    };
    let mut scene = Scene::new();
    let mut previous = None;
    for _ in 0..8 {
        let layout = text
            .layout(TextRequest {
                text: "✨",
                style: &style,
                width: TextWidth::Unbounded,
            })
            .unwrap();
        assert_eq!(layout.missing_glyph_count(), 0);
        if let Some(id) = previous {
            assert_eq!(id, layout.runs[0].font.id());
        }
        previous = Some(layout.runs[0].font.id());
        scene = Scene::new();
        layout.paint(&mut scene.painter(), Color::WHITE);
    }
    // Layout/scene outlives the font service and still renders its original face.
    scene
        .validate(zui_render::renderer::RenderLimits {
            max_font_bytes: 0,
            ..Default::default()
        })
        .unwrap();
    scene
}

fn verify_emoji(mut render: impl FnMut(&Scene, Frame) -> Vec<u8>) {
    let scene = emoji_scene();
    for scale in [1.0, 2.0] {
        let frame = Frame {
            extent: Extent::new((128.0 * scale) as u32, (96.0 * scale) as u32),
            scale,
            background: Color::BLACK,
        };
        for _ in 0..3 {
            let pixels = render(&scene, frame);
            let ink = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 10 || p[1] > 10 || p[2] > 10)
                .count();
            assert!(ink > 50, "emoji produced no visible pixels");
            #[cfg(target_os = "macos")]
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0].abs_diff(p[2]) > 30),
                "Apple emoji lost its color"
            );
        }
        let empty = render(&Scene::new(), frame);
        assert!(
            empty
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [0, 0, 0, 255]),
            "stale emoji pixels remained"
        );
        let pixels = render(&scene, frame);
        assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 10));
    }
}

#[cfg(feature = "cpu")]
#[test]
#[ignore = "requires installed system emoji fonts"]
fn cpu_system_emoji_renders_with_zero_embedded_font_budget() {
    let limits = zui_render::renderer::RenderLimits {
        max_font_bytes: 0,
        ..Default::default()
    };
    let mut cpu = zui_render_vello::CpuRenderer::new(limits);
    verify_emoji(|scene, frame| cpu.render(scene, frame).unwrap().pixels().to_vec());
    let mut retained = zui_render_vello::RetainedCpuRenderer::new(limits);
    verify_emoji(|scene, frame| retained.render(scene, frame).unwrap().pixels().to_vec());
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires installed system emoji fonts and GPU"]
fn gpu_system_emoji_renders_with_zero_embedded_font_budget() {
    let mut gpu = pollster::block_on(zui_render_vello::GpuRenderer::new(
        zui_render::renderer::RenderLimits {
            max_font_bytes: 0,
            ..Default::default()
        },
    ))
    .unwrap();
    verify_emoji(|scene, frame| gpu.render(scene, frame).unwrap().pixels().to_vec());
    verify_emoji(|scene, frame| gpu.render_retained(scene, frame).unwrap().pixels().to_vec());
}
