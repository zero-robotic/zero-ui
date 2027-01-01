//! Release benchmark with independent full-frame pixel checks.
use std::{sync::Arc, time::Instant};
use zui_core::{
    api::{
        layout::{Dimension, LayoutKind, LayoutStyle},
        view::{View, ViewSpec},
        widget::*,
    },
    tree::Tree,
};
use zui_render::{
    paint::{FontResource, Glyph, GlyphRun, Painter},
    renderer::{Frame, OffscreenRenderer, PixelBuffer},
    types::{Color, Extent, NodeId, Point, Rect, Size},
};
use zui_render_vello::{CpuRenderer, RetainedCpuRenderer};

#[derive(Clone)]
struct Cell {
    leaf: bool,
    scroll: bool,
    active: bool,
    font: Option<FontResource>,
    data: Option<Arc<[f64]>>,
}
impl ViewSpec for Cell {
    type Widget = Self;
    fn build(&self) -> Self {
        self.clone()
    }
    fn update(&self, _: &mut Self) -> Invalidation {
        unreachable!()
    }
}
impl Widget for Cell {
    fn capabilities(&self) -> WidgetCapabilities {
        WidgetCapabilities {
            dynamic_viewport: self.scroll,
            ..WidgetCapabilities::STATIC
        }
    }
    fn child_viewport(&self, _: PaintContext) -> ChildViewport {
        ChildViewport {
            translation: Point::new(0., if self.scroll && self.active { -9. } else { 0. }),
            clip: None,
        }
    }
    fn paint_foreground(&self, cx: PaintContext, p: &mut Painter<'_>) {
        if !self.leaf && !self.scroll && self.active {
            p.fill_rect(
                Rect::new(0., 0., cx.size.width, cx.size.height),
                Color::rgba(25, 140, 90, 90),
            );
        }
    }
    fn paint(&self, _: PaintContext, p: &mut Painter<'_>) {
        if !self.leaf {
            return;
        }
        let color = if self.active {
            Color::rgb(20, 160, 120)
        } else {
            Color::rgb(28, 41, 60)
        };
        p.fill_rect(Rect::new(1., 1., 62., 30.), color);
        if let Some(values) = &self.data {
            // Re-bin the source trace in the paint callback, as an uncached canvas would.
            let mut path = zui_render::paint::Path::new();
            for (i, bin) in values.as_chunks::<128>().0.iter().enumerate() {
                let point = Point::new(4. + i as f64, 16. + bin.iter().sum::<f64>() / 128.);
                if i == 0 {
                    path.move_to(point);
                } else {
                    path.line_to(point);
                }
            }
            p.stroke(path, Color::WHITE, 1.);
        } else if let Some(font) = &self.font {
            p.glyphs(
                GlyphRun {
                    font: font.clone(),
                    font_size: 12.,
                    synthesis: Default::default(),
                    normalized_coords: vec![],
                    glyphs: (0..6)
                        .map(|i| Glyph {
                            id: 17 + i,
                            x: 5. + i as f32 * 9.,
                            y: 20.,
                        })
                        .collect(),
                },
                Color::WHITE,
            );
        } else {
            for i in 0..6 {
                p.fill_rect(
                    Rect::new(4. + 9. * i as f64, 8., 6., 10. + i as f64),
                    Color::rgba(220, 230, 255, 145),
                );
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Update {
    One,
    Sparse,
    Row,
    All,
    Scroll,
    Idle,
}
struct Case {
    name: &'static str,
    side: usize,
    depth: usize,
    update: Update,
    text: bool,
}
struct Model {
    tree: Tree,
    ids: Vec<NodeId>,
    frame: Frame,
}
impl Model {
    fn new(c: &Case, font: &FontResource) -> Self {
        let n = c.side;
        let width = (n * 64) as u32;
        let height = (n * 32) as u32;
        let container = Cell {
            leaf: false,
            active: false,
            scroll: false,
            font: None,
            data: (c.name == "chart_row").then(|| {
                (0..56 * 128)
                    .map(|i| 10. * (i as f64 / 205.).sin())
                    .collect()
            }),
        };
        let make = |cell: Cell, kind, w: u32, h: u32| {
            View::new(cell).clipped(true).styled(LayoutStyle {
                kind,
                width: Dimension::Length(w as f32),
                height: Dimension::Length(h as f32),
                shrink: 0.,
                ..Default::default()
            })
        };
        let root = make(
            Cell {
                scroll: c.update == Update::Scroll,
                ..container.clone()
            },
            LayoutKind::Column,
            width,
            height,
        )
        .with_children((0..n).map(|_| {
            let mut row = make(container.clone(), LayoutKind::Row, width, 32).with_children(
                (0..n).map(|_| {
                    make(
                        Cell {
                            leaf: true,
                            font: c.text.then(|| font.clone()),
                            ..container.clone()
                        },
                        LayoutKind::Leaf,
                        64,
                        32,
                    )
                }),
            );
            for _ in 0..c.depth {
                row = make(container.clone(), LayoutKind::Column, width, 32).with_children([row]);
            }
            row
        }));
        let mut tree = Tree::from_view(root, Default::default()).unwrap();
        tree.layout(
            &mut zui_desktop::layout::TaffyLayout::default(),
            Size::new(width as f64, height as f64),
        )
        .unwrap();
        let mut leaves = vec![];
        for &row in tree.children(tree.root()).unwrap() {
            let mut row = row;
            for _ in 0..c.depth {
                row = tree.children(row).unwrap()[0];
            }
            leaves.extend_from_slice(tree.children(row).unwrap());
        }
        assert_eq!(leaves.len(), n * n);
        for (i, &id) in leaves.iter().enumerate() {
            assert_eq!(
                tree.presented_bounds(id).unwrap(),
                Rect::new((i % n * 64) as f64, (i / n * 32) as f64, 64., 32.)
            );
        }
        let ids = match c.update {
            Update::One => vec![leaves[n * n / 2 + n / 2]],
            Update::Row => vec![tree.children(tree.root()).unwrap()[n / 2]],
            Update::Sparse => (0..8).map(|i| leaves[i * 2 * n + i * 2]).collect(),
            Update::All => leaves,
            Update::Scroll => vec![tree.root()],
            Update::Idle => vec![],
        };
        Self {
            tree,
            ids,
            frame: Frame {
                extent: Extent::new(width, height),
                scale: 1.,
                background: Color::WHITE,
            },
        }
    }
    fn toggle(&mut self) {
        for &id in &self.ids {
            self.tree
                .update_widget::<Cell>(id, Invalidation::Paint, |w| w.active = !w.active)
                .unwrap();
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Complete,
    Incremental,
}
fn run(
    c: &Case,
    font: &FontResource,
    mode: Mode,
    samples: usize,
    reference: &[PixelBuffer; 2],
) -> Vec<[u64; 5]> {
    let mut model = Model::new(c, font);
    let frame = model.frame;
    let mut retained = RetainedCpuRenderer::default();
    let mut timings = Vec::new();
    const WARM: usize = 6;
    for i in 0..samples + WARM {
        let start = Instant::now();
        if i > 0 {
            model.toggle();
        }
        let previous =
            (mode == Mode::Incremental && i > 0 && retained.supports_updates(frame.extent))
                .then_some(frame);
        let (scene, damage) = model.tree.scene_update(frame, previous).unwrap();
        let prep = start.elapsed().as_nanos() as u64;
        let commands = scene.commands().len();
        let pixels = retained.render_update(&scene, frame, &damage).unwrap();
        let total = start.elapsed().as_nanos() as u64;
        // Each run alternates exactly two states. Compare all bytes outside timing.
        let expected = reference[i % 2].pixels();
        assert_eq!(pixels.pixels().len(), expected.len());
        let mut changed = 0;
        let mut max_delta = 0;
        if pixels.pixels() != expected {
            for (&a, &b) in pixels.pixels().iter().zip(expected) {
                max_delta = max_delta.max(a.abs_diff(b));
                changed += u64::from(a != b);
            }
        }
        // Same per-channel tolerance as render-check/tests/damage.rs for strokes.
        assert!(
            max_delta <= u8::from(c.name == "chart_row"),
            "{} {mode:?} frame {i}: {changed} channels, max {max_delta}",
            c.name
        );
        if i >= WARM {
            timings.push([prep, total, commands as u64, changed, u64::from(max_delta)]);
        }
    }
    timings
}
fn main() {
    let samples: usize = std::env::args()
        .nth(1)
        .map(|s| s.parse().unwrap())
        .unwrap_or(21);
    assert!(samples >= 3);
    let font = FontResource::new(
        Arc::from(include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice()),
        0,
    )
    .unwrap();
    let modes = [Mode::Complete, Mode::Incremental];
    println!(
        "case,mode,samples,update_and_scene_us_p50,total_us_p50,total_us_p95,submitted_commands_p50,max_changed_channels,max_channel_delta"
    );
    for (name, side, depth, update, text) in [
        ("small", 4, 0, Update::One, false),
        ("local", 16, 0, Update::One, false),
        ("deep", 16, 6, Update::One, false),
        ("large", 32, 0, Update::One, false),
        ("row", 16, 0, Update::Row, false),
        ("chart_row", 16, 0, Update::Row, false),
        ("sparse", 16, 0, Update::Sparse, false),
        ("glyphs", 16, 0, Update::One, true),
        ("scroll", 16, 0, Update::Scroll, false),
        ("all", 16, 0, Update::All, false),
        ("idle", 16, 0, Update::Idle, false),
    ] {
        let case = Case {
            name,
            side,
            depth,
            update,
            text,
        };
        let mut model = Model::new(&case, &font);
        model.tree.set_paint_cache_budget(0);
        let mut full = CpuRenderer::default();
        let reference = std::array::from_fn(|i| {
            if i > 0 {
                model.toggle();
            }
            full.render(&model.tree.scene().unwrap(), model.frame)
                .unwrap()
        });
        assert_eq!(
            reference[0].pixels() == reference[1].pixels(),
            update == Update::Idle
        );
        let mut results = [vec![], vec![]];
        for round in 0..4 {
            for offset in 0..modes.len() {
                let index = (offset + round) % modes.len();
                results[index].extend(run(&case, &font, modes[index], samples, &reference));
            }
        }
        for (mode, mut records) in modes.iter().zip(results) {
            let n = records.len();
            let mut percentile = |column: usize, p: usize| {
                records.sort_unstable_by_key(|r| r[column]);
                records[(n * p).div_ceil(100) - 1][column] as f64
            };
            println!(
                "{name},{mode:?},{n},{:.3},{:.3},{:.3},{},{},{}",
                percentile(0, 50) / 1000.,
                percentile(1, 50) / 1000.,
                percentile(1, 95) / 1000.,
                percentile(2, 50),
                percentile(3, 100),
                percentile(4, 100)
            );
        }
    }
}
