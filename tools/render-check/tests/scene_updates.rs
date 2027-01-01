//! Compare a real stream of tree submissions to independent, uncached full frames.
use zui_core::{
    api::{
        layout::{Dimension, LayoutError, LayoutKind, LayoutStyle},
        widget::*,
    },
    tree::Tree,
};
use zui_render::{
    paint::{Filter, Layer, Painter, Scene},
    renderer::{Frame, FrameDamage},
    types::{Color, Extent, Point, Rect, Size},
};

#[derive(Default)]
struct Tile {
    x: f64,
    active: bool,
    filter: bool,
    scroll: f64,
}
impl Widget for Tile {
    fn capabilities(&self) -> WidgetCapabilities {
        WidgetCapabilities {
            dynamic_viewport: true,
            ..WidgetCapabilities::STATIC
        }
    }
    fn child_viewport(&self, _: PaintContext) -> ChildViewport {
        ChildViewport {
            translation: Point::new(self.scroll, 0.),
            clip: None,
        }
    }
    fn paint(&self, c: PaintContext, p: &mut Painter<'_>) {
        let paint = |p: &mut Painter<'_>| {
            p.fill_rect(
                Rect::new(self.x, 5., 24., 18.),
                if self.active {
                    Color::rgba(210, 35, 55, 190)
                } else {
                    Color::rgba(15, 170, 30, 160)
                },
            )
        };
        if self.filter {
            p.with_layer(
                Layer {
                    filter: Filter::GaussianBlur { sigma: 2. },
                    ..Default::default()
                },
                paint,
            );
        } else if c.size.width < 100. {
            paint(p);
        }
    }
    fn paint_foreground(&self, c: PaintContext, p: &mut Painter<'_>) {
        if c.size.width > 100. {
            p.fill_rect(Rect::new(6., 10., 240., 6.), Color::rgba(20, 40, 170, 90));
        }
    }
}
fn make() -> Tree {
    let mut t = Tree::new(
        Tile::default(),
        LayoutStyle {
            kind: LayoutKind::Row,
            ..Default::default()
        },
        Default::default(),
    )
    .unwrap();
    for i in 0..8 {
        let id = t
            .insert(
                t.root(),
                i,
                Tile::default(),
                LayoutStyle {
                    width: Dimension::Length(40.),
                    height: Dimension::Length(32.),
                    ..Default::default()
                },
            )
            .unwrap();
        if i != 0 {
            t.set_clip(id, true).unwrap();
        }
    }
    t
}
fn check(mut render: impl FnMut(&Scene, Frame, &FrameDamage, &Scene)) {
    let mut tree = make();
    let mut reference = make();
    reference.set_paint_cache_budget(0);
    let mut previous = None;
    let mut frame = Frame {
        extent: Extent::new(400, 120),
        scale: 1.25,
        background: Color::BLACK,
    };
    for step in 0..13 {
        if step == 7 {
            frame.background = Color::WHITE;
        }
        if step == 8 {
            frame.scale = 1.5;
            frame.extent = Extent::new(480, 144);
        }
        for t in [&mut tree, &mut reference] {
            let root = t.root();
            let children = t.children(root).unwrap().to_vec();
            let mut change = |i: usize, f: fn(&mut Tile)| {
                t.update_widget(children[i], Invalidation::Paint, f)
                    .unwrap()
            };
            match step {
                1 => change(2, |w| w.active = true),
                2 => change(0, |w| w.x = 84.), // Old ink and new overflow over another tile.
                3 => {
                    change(2, |w| w.active = false);
                    change(6, |w| w.active = true);
                }
                5 => t
                    .update_widget::<Tile>(root, Invalidation::Paint, |w| w.scroll = -8.)
                    .unwrap(),
                6 => change(4, |w| w.active = true),
                9 => change(2, |w| w.filter = true),
                10 => change(3, |w| w.active = true),
                11 => t.remove(children[2]).unwrap(),
                12 => t
                    .reorder(root, &children.into_iter().rev().collect::<Vec<_>>())
                    .unwrap(),
                _ => {}
            }
            t.layout(
                &mut zui_desktop::layout::TaffyLayout::default(),
                Size::new(320., 96.),
            )
            .unwrap();
        }
        let (scene, damage) = tree.scene_update(frame, previous).unwrap();
        match step {
            1 | 2 | 3 | 6 => assert!(
                matches!(&damage,FrameDamage::Regions(r) if !r.is_empty()),
                "step {step}: {damage:?}"
            ),
            4 => assert!(matches!(&damage,FrameDamage::Regions(r) if r.is_empty())),
            _ => assert_eq!(damage, FrameDamage::Full, "step {step}"),
        }
        let expected = reference.scene().unwrap();
        if step == 1 {
            assert!(scene.commands().len() < expected.commands().len());
        }
        render(&scene, frame, &damage, &expected);
        previous = Some(frame);
    }
}
#[cfg(any(feature = "cpu", feature = "gpu"))]
fn compare(actual: &[u8], expected: &[u8], damage: &FrameDamage) {
    assert_eq!(actual.len(), expected.len());
    // Vello's partial and full raster paths round premultiplied alpha
    // differently by at most one level (same tolerance as damage.rs).
    let max = actual
        .iter()
        .zip(expected)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(max <= 1, "{damage:?}: max delta {max}");
}
#[cfg(feature = "cpu")]
#[test]
fn regional_cpu_matches_complete_scene() {
    use zui_render::renderer::OffscreenRenderer;
    let mut retained = zui_render_vello::RetainedCpuRenderer::default();
    let mut full = zui_render_vello::CpuRenderer::default();
    check(|scene, frame, damage, reference| {
        let actual = retained.render_update(scene, frame, damage).unwrap();
        let expected = full.render(reference, frame).unwrap();
        compare(actual.pixels(), expected.pixels(), damage);
    });
}
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter"]
fn regional_gpu_matches_complete_scene() {
    use zui_render::renderer::OffscreenRenderer;
    let mut gpu =
        pollster::block_on(zui_render_vello::GpuRenderer::new(Default::default())).unwrap();
    check(|scene, frame, damage, reference| {
        let actual = gpu.render_retained_update(scene, frame, damage).unwrap();
        let expected = gpu.render(reference, frame).unwrap();
        compare(actual.pixels(), expected.pixels(), damage);
    });
}

#[test]
fn failed_present_and_disabled_cache_require_complete_scene() {
    let mut t = make();
    t.layout(
        &mut zui_desktop::layout::TaffyLayout::default(),
        Size::new(320., 96.),
    )
    .unwrap();
    let frame = Frame {
        extent: Extent::new(320, 96),
        scale: 1.,
        background: Color::BLACK,
    };
    let (original, _) = t.scene_update(frame, None).unwrap();
    let id = t.children(t.root()).unwrap()[2];
    t.update_widget::<Tile>(id, Invalidation::Paint, |w| w.active = true)
        .unwrap();
    let (_, patch) = t.scene_update(frame, Some(frame)).unwrap();
    assert!(matches!(patch, FrameDamage::Regions(_)));
    let (retry, damage) = t.scene_update(frame, None).unwrap();
    assert_eq!(damage, FrameDamage::Full);
    assert!(!retry.same_commands(&original));
    t.set_paint_cache_budget(0);
    let (uncached, damage) = t.scene_update(frame, Some(frame)).unwrap();
    assert_eq!(damage, FrameDamage::Full);
    assert!(retry.same_commands(&uncached));
    assert_eq!(t.paint_cache_stats().retained_bytes, 0);
}

#[test]
fn prepare_updates_unchanged_sibling_geometry() {
    struct Probe(bool);
    impl Widget for Probe {
        fn prepare(&mut self, _: PrepareContext) -> Result<(), LayoutError> {
            self.0 = !self.0;
            Ok(())
        }
        fn paint(&self, _: PaintContext, p: &mut Painter<'_>) {
            p.fill_rect(
                Rect::new(0., 0., 2., 2.),
                if self.0 { Color::WHITE } else { Color::BLACK },
            );
        }
    }
    let mut t = make();
    t.insert(t.root(), 0, Probe(false), Default::default())
        .unwrap();
    let size = Size::new(320., 96.);
    let mut layout = zui_desktop::layout::TaffyLayout::default();
    t.layout(&mut layout, size).unwrap();
    let first = t.scene().unwrap();
    let id = t.children(t.root()).unwrap()[1];
    t.update_widget::<Tile>(id, Invalidation::Layout, |_| {})
        .unwrap();
    t.layout(&mut layout, size).unwrap();
    let next = t.scene().unwrap();
    assert!(!first.same_commands(&next));
    t.set_paint_cache_budget(0);
    assert!(next.same_commands(&t.scene().unwrap()));
}

#[cfg(feature = "cpu")]
#[test]
fn renderer_rejects_missing_base_and_invalid_damage() {
    use zui_render::renderer::{DamageRect, RenderError};
    let mut renderer = zui_render_vello::RetainedCpuRenderer::default();
    let scene = Scene::new();
    let frame = Frame {
        extent: Extent::new(32, 32),
        scale: 1.,
        background: Color::BLACK,
    };
    let idle = FrameDamage::Regions(vec![]);
    let invalid = FrameDamage::Regions(vec![DamageRect {
        x: u32::MAX,
        y: 0,
        width: 1,
        height: 1,
    }]);
    for damage in [&idle, &invalid, &idle] {
        if damage == &invalid {
            renderer.render(&scene, frame).unwrap();
        }
        assert!(matches!(
            renderer.render_update(&scene, frame, damage),
            Err(RenderError::InvalidTarget)
        ));
    }
}
