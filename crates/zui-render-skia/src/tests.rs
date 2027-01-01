use super::*;
use skrifa::MetadataProvider;
use std::sync::Arc;
use zui_render::paint::{FontResource, Glyph, ImageResource};
use zui_render::types::Rect;

fn frame() -> Frame {
    Frame {
        extent: Extent::new(64, 64),
        scale: 2.,
        background: Color::TRANSPARENT,
    }
}

fn pixel(buffer: &PixelBuffer, x: usize, y: usize) -> &[u8] {
    let i = buffer.stride() * y + x * 4;
    &buffer.pixels()[i..i + 4]
}

#[test]
fn respects_device_clips_transforms_and_premultiplied_rgba() {
    let mut scene = Scene::new();
    let mut p = scene.painter();
    p.with_transform(Affine::translate(2., 3.), |p| {
        p.with_clip(Path::rectangle(Rect::new(0., 0., 4., 4.)), |p| {
            p.fill_rect(Rect::new(-1., -1., 12., 12.), Color::rgba(255, 0, 0, 128));
        });
    });
    p.stroke(
        Path::rectangle(Rect::new(10., 10., 6., 6.)),
        Color::WHITE,
        2.,
    );
    let image = ImageResource::from_rgba8(
        Extent::new(2, 1),
        vec![0, 255, 0, 255, 0, 0, 255, 255],
        Default::default(),
    )
    .unwrap();
    for (y, sampling) in [
        (20., ImageSampling::Nearest),
        (24., ImageSampling::Bilinear),
    ] {
        p.with_transform(Affine::translate(0., y), |p| {
            p.image(image.clone(), sampling)
        });
    }
    let pixels = SkiaRenderer::new(Default::default())
        .render(&scene, frame())
        .unwrap();
    assert_eq!(pixel(&pixels, 4, 6), [128, 0, 0, 128]);
    assert_eq!(pixel(&pixels, 12, 6), [0; 4]);
    assert_eq!(pixel(&pixels, 3, 5), [0; 4]);
    assert_eq!(pixel(&pixels, 20, 26), [255; 4]);
    assert_eq!(pixel(&pixels, 26, 26), [0; 4]);
    assert_eq!(pixel(&pixels, 1, 40), [0, 255, 0, 255]);
    assert_eq!(pixel(&pixels, 2, 40), [0, 0, 255, 255]);
    assert!(pixel(&pixels, 1, 48)[2] > 0);
}

#[test]
fn draws_positioned_chinese_glyphs_at_different_weights() {
    let bytes = include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice();
    let font = skrifa::FontRef::new(bytes).unwrap();
    let id = font.charmap().map('中').unwrap().to_u32();
    let face = FontResource::new(Arc::from(bytes), 0).unwrap();
    let mut renderer = SkiaRenderer::new(Default::default());
    let ink = |renderer: &mut SkiaRenderer, coords| {
        let mut scene = Scene::new();
        scene.painter().glyphs(
            GlyphRun {
                font: face.clone(),
                font_size: 22.,
                glyphs: vec![Glyph { id, x: 4., y: 25. }],
                normalized_coords: coords,
                synthesis: Default::default(),
            },
            Color::WHITE,
        );
        let pixels = renderer.render(&scene, frame()).unwrap();
        pixels
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u32::from(p[3]))
            .sum::<u32>()
    };
    let regular = ink(&mut renderer, vec![]);
    assert!(regular > 0);
    // Simulate a platform manager rejecting a valid face in a collection.
    renderer.faces.insert(face.id(), None);
    let fallback = ink(&mut renderer, vec![]);
    assert!(fallback > 0);
    assert!(ink(&mut renderer, vec![16384]) > fallback);
}

#[test]
fn rejects_invalid_commands_before_rasterizing() {
    let scene = Scene::from_commands(vec![Command::PopClip]);
    assert!(matches!(
        SkiaRenderer::new(Default::default()).render(&scene, frame()),
        Err(RenderError::UnbalancedScope)
    ));
}
