//! Generated sbix fixture: no system font or licensed emoji asset is needed.
use std::sync::Arc;
use zui_render::paint::{FontResource, FontSource, Glyph, GlyphRun, Scene};
use zui_render::renderer::{Frame, OffscreenRenderer, RenderLimits};
use zui_render::types::{Color, Extent};

fn bitmap_collection() -> Arc<[u8]> {
    let original = include_bytes!("../../../assets/fonts/NotoSansSC.ttf");
    let count = u16::from_be_bytes(original[4..6].try_into().unwrap()) as usize;
    let mut tables = Vec::new();
    let mut glyph_count = 0usize;
    for i in 0..count {
        let r = &original[12 + i * 16..12 + (i + 1) * 16];
        let tag: [u8; 4] = r[..4].try_into().unwrap();
        let offset = u32::from_be_bytes(r[8..12].try_into().unwrap()) as usize;
        let len = u32::from_be_bytes(r[12..16].try_into().unwrap()) as usize;
        let data = original[offset..offset + len].to_vec();
        if tag == *b"maxp" {
            glyph_count = u16::from_be_bytes(data[4..6].try_into().unwrap()) as usize;
        }
        tables.push((tag, data));
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 8, 8);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[255, 30, 0, 255].repeat(64))
            .unwrap();
    }
    let mut sbix = Vec::new();
    sbix.extend_from_slice(&[0, 1, 0, 1]);
    sbix.extend_from_slice(&1u32.to_be_bytes());
    sbix.extend_from_slice(&12u32.to_be_bytes());
    sbix.extend_from_slice(&32u16.to_be_bytes());
    sbix.extend_from_slice(&72u16.to_be_bytes());
    let start = 4 + (glyph_count + 1) * 4;
    for glyph in 0..=glyph_count {
        let offset = start + if glyph > 1 { 8 + png.len() } else { 0 };
        sbix.extend_from_slice(&(offset as u32).to_be_bytes());
    }
    sbix.extend_from_slice(&[0, 0, 0, 0]);
    sbix.extend_from_slice(b"png ");
    sbix.extend_from_slice(&png);
    tables.push((*b"sbix", sbix));
    tables.sort_by_key(|(tag, _)| *tag);
    let count = tables.len();
    // Two faces share all tables. SFNT offsets are relative to the collection.
    let mut collection = b"ttcf\0\x01\0\0\0\0\0\x02\0\0\0\x14\0\0\0\x14".to_vec();
    let mut header = original[..12].to_vec();
    header[4..6].copy_from_slice(&(count as u16).to_be_bytes());
    let power = (count as u16).ilog2() as u16;
    let search = (1u16 << power) * 16;
    header[6..8].copy_from_slice(&search.to_be_bytes());
    header[8..10].copy_from_slice(&power.to_be_bytes());
    header[10..12].copy_from_slice(&((count as u16) * 16 - search).to_be_bytes());
    collection.extend_from_slice(&header);
    collection.resize(20 + 12 + count * 16, 0);
    for (i, (tag, data)) in tables.into_iter().enumerate() {
        let at = 20 + 12 + i * 16;
        let offset = collection.len() as u32;
        collection[at..at + 4].copy_from_slice(&tag);
        collection[at + 8..at + 12].copy_from_slice(&offset.to_be_bytes());
        collection[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        collection.extend(data);
        collection.resize((collection.len() + 3) & !3, 0);
    }
    collection.into()
}
fn verify(renderer: &mut impl OffscreenRenderer) {
    let source = FontSource::new(bitmap_collection()).unwrap();
    let font = FontResource::from_source(source, 1).unwrap();
    for size in [32.0, 160.0] {
        let mut scene = Scene::new();
        scene.painter().glyphs(
            GlyphRun {
                synthesis: Default::default(),
                font: font.clone(),
                font_size: size,
                glyphs: vec![Glyph {
                    id: 1,
                    x: 12.0,
                    y: 64.0,
                }],
                normalized_coords: vec![],
            },
            Color::WHITE,
        );
        for scale in [1.0, 2.0] {
            let frame = Frame {
                extent: Extent::new(256, 192),
                scale,
                background: Color::BLACK,
            };
            for _ in 0..3 {
                let pixels = renderer.render(&scene, frame).unwrap();
                assert!(
                    pixels
                        .pixels()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[0] > 200 && p[1] < 80 && p[2] < 20),
                    "bitmap was not rendered in color"
                );
            }
        }
    }
}
#[cfg(feature = "cpu")]
#[test]
fn cpu_bitmap_collection_nonzero_face_and_large_size() {
    verify(&mut zui_render_vello::CpuRenderer::new(
        RenderLimits::default(),
    ));
}
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires GPU"]
fn gpu_bitmap_collection_nonzero_face_and_large_size() {
    verify(
        &mut pollster::block_on(zui_render_vello::GpuRenderer::new(RenderLimits::default()))
            .unwrap(),
    );
}

#[cfg(feature = "cpu")]
#[test]
fn decoded_bitmap_budget_counts_unique_glyphs_and_failure_is_retryable() {
    let font = FontResource::new(bitmap_collection(), 1).unwrap();
    let mut scene = Scene::new();
    scene.painter().glyphs(
        GlyphRun {
            synthesis: Default::default(),
            font,
            font_size: 32.0,
            glyphs: (0..8)
                .map(|i| Glyph {
                    id: 1,
                    x: (i * 12) as f32,
                    y: 64.0,
                })
                .collect(),
            normalized_coords: vec![],
        },
        Color::WHITE,
    );
    let frame = Frame {
        extent: Extent::new(256, 96),
        scale: 1.0,
        background: Color::BLACK,
    };
    let mut renderer = zui_render_vello::CpuRenderer::new(RenderLimits {
        max_images: 1,
        max_image_bytes: 8 * 8 * 4,
        ..Default::default()
    });
    renderer.render(&scene, frame).unwrap();
    renderer.render(&scene, frame).unwrap();
    let mut constrained = zui_render_vello::CpuRenderer::new(RenderLimits {
        max_image_bytes: 8 * 8 * 4 - 1,
        ..Default::default()
    });
    constrained.set_glyph_error_policy(zui_render_vello::GlyphErrorPolicy::Strict);
    for _ in 0..2 {
        assert!(constrained.render(&scene, frame).is_err());
        constrained.render(&Scene::new(), frame).unwrap();
    }
}

fn moving_scene(font: &FontResource, x: Option<f32>) -> Scene {
    let mut scene = Scene::new();
    scene.painter().fill(
        zui_render::paint::Path::rectangle(zui_render::types::Rect::new(180.0, 10.0, 20.0, 20.0)),
        Color::rgb(0, 100, 180),
    );
    if let Some(x) = x {
        scene.painter().with_clip(
            zui_render::paint::Path::rectangle(zui_render::types::Rect::new(0., 0., 150., 90.)),
            |p| {
                p.glyphs(
                    GlyphRun {
                        synthesis: Default::default(),
                        font: font.clone(),
                        font_size: 32.,
                        glyphs: vec![Glyph { id: 1, x, y: 64. }],
                        normalized_coords: vec![],
                    },
                    Color::WHITE,
                );
            },
        );
    }
    scene
}
#[cfg(feature = "cpu")]
#[test]
fn prepared_bitmap_scene_has_local_damage_and_matches_full_cpu() {
    let font = FontResource::new(bitmap_collection(), 1).unwrap();
    let mut full = zui_render_vello::CpuRenderer::default();
    let mut retained = zui_render_vello::RetainedCpuRenderer::default();
    for scale in [1., 2.] {
        let frame = Frame {
            extent: Extent::new((256. * scale) as u32, (96. * scale) as u32),
            scale,
            background: Color::BLACK,
        };
        for (i, x) in [Some(10.), Some(24.), Some(140.), None, Some(12.)]
            .into_iter()
            .enumerate()
        {
            let scene = moving_scene(&font, x);
            let expected = full.render(&scene, frame).unwrap();
            assert_eq!(
                retained.render(&scene, frame).unwrap().pixels(),
                expected.pixels()
            );
            if i > 0 {
                assert!(
                    retained.damage_stats().rasterized_pixels
                        < retained.damage_stats().total_pixels / 2
                );
            }
            retained.render(&scene, frame).unwrap();
            assert!(retained.damage_stats().reused_frame);
        }
    }
}
#[cfg(feature = "cpu")]
#[test]
fn glyph_budget_failure_paints_new_frames_and_reports_without_rewriting_source() {
    let font = FontResource::new(bitmap_collection(), 1).unwrap();
    let mut renderer = zui_render_vello::RetainedCpuRenderer::new(RenderLimits {
        max_image_bytes: 0,
        ..Default::default()
    });
    let frame = Frame {
        extent: Extent::new(256, 96),
        scale: 1.,
        background: Color::BLACK,
    };
    let a = moving_scene(&font, Some(10.));
    let pixels = renderer.render(&a, frame).unwrap().pixels().to_vec();
    let stats = renderer.glyph_preparation_stats().clone();
    assert_eq!(stats.placeholder_glyphs, 1);
    assert_eq!(stats.issues.len(), 1);
    assert_eq!(
        stats.issues[0].kind,
        zui_render_vello::GlyphIssueKind::ImageBudget
    );
    assert!(
        a.commands()
            .iter()
            .any(|c| matches!(c, zui_render::paint::Command::Glyphs { .. }))
    );
    for _ in 0..3 {
        renderer.render(&a, frame).unwrap();
        assert_eq!(renderer.glyph_preparation_stats(), &stats);
    }
    let b = moving_scene(&font, Some(50.));
    assert_ne!(renderer.render(&b, frame).unwrap().pixels(), pixels);
    assert!(renderer.damage_stats().rasterized_pixels < renderer.damage_stats().total_pixels);
    renderer.set_glyph_error_policy(zui_render_vello::GlyphErrorPolicy::Strict);
    assert!(matches!(
        renderer.render(&b, frame),
        Err(zui_render::renderer::RenderError::SceneTooComplex)
    ));
    renderer.set_glyph_error_policy(zui_render_vello::GlyphErrorPolicy::Placeholder);
    renderer.render(&b, frame).unwrap();
}
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires GPU"]
fn prepared_bitmap_scene_has_local_damage_and_matches_full_gpu() {
    let font = FontResource::new(bitmap_collection(), 1).unwrap();
    let mut gpu =
        pollster::block_on(zui_render_vello::GpuRenderer::new(Default::default())).unwrap();
    for scale in [1., 2.] {
        let frame = Frame {
            extent: Extent::new((256. * scale) as u32, (96. * scale) as u32),
            scale,
            background: Color::BLACK,
        };
        for (i, x) in [Some(10.), Some(24.), Some(140.), None, Some(12.)]
            .into_iter()
            .enumerate()
        {
            let scene = moving_scene(&font, x);
            let full = gpu.render(&scene, frame).unwrap();
            let retained = gpu.render_retained(&scene, frame).unwrap();
            assert_eq!(full.pixels(), retained.pixels());
            if i > 0 {
                assert!(gpu.damage_stats().rasterized_pixels < gpu.damage_stats().total_pixels / 2);
            }
        }
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires GPU"]
fn gpu_glyph_budget_failure_continues_presenting_changed_frames() {
    let font = FontResource::new(bitmap_collection(), 1).unwrap();
    let mut gpu = pollster::block_on(zui_render_vello::GpuRenderer::new(RenderLimits {
        max_image_bytes: 0,
        ..Default::default()
    }))
    .unwrap();
    let frame = Frame {
        extent: Extent::new(256, 96),
        scale: 1.,
        background: Color::BLACK,
    };
    let first = gpu
        .render_retained(&moving_scene(&font, Some(10.)), frame)
        .unwrap();
    assert_eq!(gpu.glyph_preparation_stats().placeholder_glyphs, 1);
    let second = gpu
        .render_retained(&moving_scene(&font, Some(50.)), frame)
        .unwrap();
    assert_ne!(first.pixels(), second.pixels());
    assert!(gpu.damage_stats().rasterized_pixels < gpu.damage_stats().total_pixels);
    gpu.render_retained(&moving_scene(&font, None), frame)
        .unwrap();
    assert_eq!(gpu.glyph_preparation_stats().placeholder_glyphs, 0);
}

#[cfg(feature = "cpu")]
#[test]
fn corrupt_bitmap_is_reported_and_does_not_block_following_frames() {
    let mut bytes = bitmap_collection().to_vec();
    let signature = b"\x89PNG\r\n\x1a\n";
    let offset = bytes
        .windows(signature.len())
        .position(|w| w == signature)
        .unwrap();
    bytes[offset] = 0;
    let font = FontResource::new(bytes.into(), 1).unwrap();
    let mut renderer = zui_render_vello::RetainedCpuRenderer::default();
    let frame = Frame {
        extent: Extent::new(256, 96),
        scale: 1.,
        background: Color::BLACK,
    };
    let first = renderer
        .render(&moving_scene(&font, Some(10.)), frame)
        .unwrap()
        .pixels()
        .to_vec();
    assert_eq!(
        renderer.glyph_preparation_stats().issues[0].kind,
        zui_render_vello::GlyphIssueKind::InvalidBitmap
    );
    assert_ne!(
        renderer
            .render(&moving_scene(&font, Some(50.)), frame)
            .unwrap()
            .pixels(),
        first
    );
    renderer.render(&moving_scene(&font, None), frame).unwrap();
    assert!(renderer.glyph_preparation_stats().issues.is_empty());
}
