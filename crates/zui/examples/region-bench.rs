//! cargo run --release -p zui --no-default-features --features desktop --example region-bench
use std::{hint::black_box, time::Instant};
use zui::{
    api::view::View,
    app::{
        ViewApplication,
        reactive::{Component, ReactiveApplication, Region},
        state::Property,
    },
    widgets::column,
};
struct Model {
    regions: Vec<Region>,
    tail: Property<bool>,
}
impl Component for Model {
    fn view(&self) -> View {
        column(self.regions.iter().map(Region::view)).build()
    }
}
fn main() {
    for n in [100, 1000, 10000] {
        let app = ReactiveApplication::new(|scope, _| {
            let tail = scope.property(false);
            let regions = (0..n)
                .map(|i| {
                    let flag = if i + 1 == n {
                        tail.clone()
                    } else {
                        scope.property(false)
                    };
                    Region::new(move || {
                        black_box(flag.get());
                        column([]).build()
                    })
                })
                .collect();
            Model { regions, tail }
        });
        let mut tree = zui_core::tree::Tree::from_view(
            app.view(),
            zui_core::tree::TreeLimits {
                max_nodes: n + 1,
                max_depth: 8,
            },
        )
        .unwrap();
        for dirty in [false, true] {
            app.component().tail.set(dirty).unwrap();
            let mut samples = Vec::new();
            for _ in 0..21 {
                let start = Instant::now();
                for _ in 0..100 {
                    assert_eq!(black_box(&app).view_is_dirty(), dirty);
                }
                samples.push(start.elapsed().as_nanos() as f64 / 100.);
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "{n} dirty={dirty} check_ns p50={:.1} p95={:.1}",
                samples[10], samples[19]
            );
        }
        // Include the write, dependency collection, view generation and subtree
        // reconciliation. No text shaping, layout, rasterization or window I/O.
        app.component().tail.set(false).unwrap();
        let mut samples = Vec::new();
        for i in 0..211 {
            let start = Instant::now();
            app.component().tail.set(i % 2 == 0).unwrap();
            assert!(app.view_is_dirty());
            let zui::app::ViewUpdate::Subtree { root, view } =
                app.view_update(&zui_desktop::app::view_context(&tree))
            else {
                panic!("expected a single update")
            };
            tree.reconcile_subtree(root, view).unwrap();
            assert!(!app.view_is_dirty());
            if i > 10 {
                samples.push(start.elapsed().as_nanos());
            }
        }
        samples.sort_unstable();
        println!("{n} edit_ns p50={} p95={}", samples[99], samples[189]);
    }
}
