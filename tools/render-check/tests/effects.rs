//! The same logical scene and interior pixel assertions for all offscreen adapters.
#![cfg(any(feature = "cpu", feature = "gpu", feature = "skia"))]
#[path = "support/effects.rs"]
mod effects;
use effects::check;
#[cfg(feature = "cpu")]
use {
    effects::{frame, sample},
    zui_render::{paint::Scene, renderer::OffscreenRenderer},
};
#[cfg(feature = "cpu")]
#[test]
fn vello_cpu() {
    check(&mut zui_render_vello::CpuRenderer::default());
}
#[cfg(feature = "skia")]
#[test]
fn skia_cpu() {
    check(&mut zui_render_skia::SkiaRenderer::new(Default::default()));
}
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a real GPU adapter"]
fn vello_gpu() {
    let mut gpu =
        pollster::block_on(zui_render_vello::GpuRenderer::new(Default::default())).unwrap();
    check(&mut gpu);
    check_damage(|scene, frame| {
        let actual = gpu.render_retained(scene, frame).unwrap();
        assert_eq!(actual.pixels(), gpu.render(scene, frame).unwrap().pixels());
        gpu.damage_stats()
    });
}

#[cfg(feature = "cpu")]
#[test]
fn retained_layers_do_not_leave_stale_pixels() {
    let mut retained = zui_render_vello::RetainedCpuRenderer::default();
    let mut full = zui_render_vello::CpuRenderer::default();
    for x in [0., 8., -16.] {
        let mut scene = Scene::new();
        scene
            .painter()
            .with_transform(zui_render::types::Affine::translate(x, 0.), |p| {
                p.append(&sample())
            });
        assert_eq!(
            retained.render(&scene, frame(1)).unwrap().pixels(),
            full.render(&scene, frame(1)).unwrap().pixels()
        );
    }
}

#[cfg(feature = "cpu")]
#[test]
fn local_layer_damage() {
    let mut retained = zui_render_vello::RetainedCpuRenderer::default();
    let mut full = zui_render_vello::CpuRenderer::default();
    check_damage(|scene, frame| {
        let actual = retained.render(scene, frame).unwrap();
        assert_eq!(actual.pixels(), full.render(scene, frame).unwrap().pixels());
        retained.damage_stats()
    });
}

#[cfg(any(feature = "cpu", feature = "gpu"))]
fn check_damage(
    mut render: impl FnMut(
        &zui_render::paint::Scene,
        zui_render::renderer::Frame,
    ) -> zui_render_vello::DamageStats,
) {
    use zui_render::{
        paint::*,
        types::{Affine, Color, Extent, Rect},
    };
    let frame = zui_render::renderer::Frame {
        extent: Extent::new(640, 384),
        scale: 1.25,
        ..effects::frame(1)
    };
    for step in 0..8 {
        let mut scene = Scene::new();
        let mut p = scene.painter();
        p.fill_rect(
            Rect::new(90., 90., 4., 4.),
            if step == 0 {
                Color::BLACK
            } else {
                Color::WHITE
            },
        );
        if step < 5 {
            p.with_transform(
                Affine::translate(if step < 2 { 88. } else { 150. }, 80.),
                |p| {
                    p.with_clip(Path::rectangle(Rect::new(-8., -8., 70., 60.)), |p| {
                        p.with_layer(
                            Layer {
                                opacity: if step < 3 { 0.75 } else { 0.5 },
                                blend: BlendMode::Multiply,
                                filter: Filter::DropShadow {
                                    dx: 9.,
                                    dy: -6.,
                                    sigma: 3.,
                                    color: Color::BLACK,
                                },
                            },
                            |p| {
                                p.with_layer(
                                    Layer {
                                        filter: Filter::GaussianBlur { sigma: 2. },
                                        ..Default::default()
                                    },
                                    |p| {
                                        p.fill_rect(
                                            Rect::new(0., 0., 36., 36.),
                                            Color::rgb(220, 110, 55),
                                        );
                                    },
                                );
                            },
                        );
                    });
                },
            );
        }
        if step == 6 {
            p.with_layer(
                Layer {
                    filter: Filter::DropShadow {
                        dx: 18.,
                        dy: 0.,
                        sigma: 2.,
                        color: Color::BLACK,
                    },
                    ..Default::default()
                },
                |p| p.fill_rect(Rect::new(-12., 60., 8., 20.), Color::WHITE),
            );
        }
        let stats = render(&scene, frame);
        if step > 0 {
            assert!(
                stats.rasterized_pixels < stats.total_pixels,
                "{step}: {stats:?}"
            );
            assert_eq!(stats.reused_frame, step == 4);
        }
    }
}
