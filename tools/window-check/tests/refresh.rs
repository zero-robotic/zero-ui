use std::time::Duration;
use zui_core::api::{layout::Dimension, view::View};
use zui_desktop::app::{Application, RefreshPhase, ViewAction, ViewApplication, WidgetHost};
use zui_desktop::text::ParleyText;
use zui_render::platform::{InputEvent, WindowAction, WindowEvent, WindowMetrics};
use zui_render::types::{Extent, Point};
use zui_widgets::column;

struct Model {
    wakes: usize,
    inputs: usize,
    exit_at: usize,
}
impl ViewApplication for Model {
    type Message = ();
    fn view(&self) -> View {
        column([])
            .style(|style| {
                style.width = Dimension::Length(100.0 + self.wakes as f32);
                style.height = Dimension::Length(100.0);
            })
            .build()
    }
    fn update(&mut self, event: WindowEvent, _: WindowMetrics, _: Duration) -> ViewAction {
        if event == WindowEvent::Wake {
            self.wakes += 1;
            ViewAction {
                rebuild: true,
                window: WindowAction {
                    exit: self.wakes == self.exit_at,
                    redraw: true,
                    wake_at: Some(Duration::from_secs(100 - self.wakes as u64)),
                },
            }
        } else {
            if matches!(event, WindowEvent::Input(_)) {
                self.inputs += 1;
            }
            ViewAction::default()
        }
    }
}
fn metrics() -> WindowMetrics {
    WindowMetrics {
        extent: Extent::new(800, 480),
        scale: 1.0,
        occluded: false,
    }
}
fn host(exit_at: usize) -> WidgetHost<Model, zui_desktop::layout::TaffyLayout, ParleyText> {
    WidgetHost::new(
        Model {
            wakes: 0,
            inputs: 0,
            exit_at,
        },
        Default::default(),
        ParleyText::default(),
        Default::default(),
    )
    .unwrap()
}
#[test]
fn wakes_preserve_model_updates_merge_deadlines_and_stop_on_exit() {
    let mut host = host(3);
    host.set_profiling(true);
    let result = host
        .update_batch(vec![WindowEvent::Wake; 10], metrics(), Duration::ZERO)
        .unwrap();
    assert_eq!(host.model().wakes, 3);
    assert!(result.exit && result.redraw);
    assert_eq!(result.wake_at, Some(Duration::from_secs(97)));
    assert_eq!(
        host.refresh_metrics().phase(RefreshPhase::Animation).calls,
        0
    );
    assert_eq!(host.refresh_metrics().rebuild_requests, 3);
    assert_eq!(host.refresh_metrics().coalesced_rebuilds, 2);
}
#[test]
fn input_barriers_commit_geometry_and_preserve_every_input() {
    let mut host = host(100);
    host.set_profiling(true);
    let input = WindowEvent::Input(InputEvent::PointerMoved(Point::new(400.0, 400.0)));
    host.update_batch(
        [WindowEvent::Wake, WindowEvent::Wake, input.clone(), input],
        metrics(),
        Duration::ZERO,
    )
    .unwrap();
    assert_eq!(host.model().inputs, 2);
    assert_eq!(
        host.tree()
            .layout_box(host.tree().root())
            .unwrap()
            .bounds
            .size
            .width,
        102.0
    );
    assert_eq!(host.refresh_metrics().phase(RefreshPhase::View).calls, 1);
    assert_eq!(host.refresh_metrics().phase(RefreshPhase::Input).calls, 2);
    assert_eq!(
        host.refresh_metrics().phase(RefreshPhase::Animation).calls,
        2
    );
    let before = host.refresh_metrics().phase(RefreshPhase::Animation).calls;
    host.update_batch([], metrics(), Duration::ZERO).unwrap();
    assert_eq!(
        host.refresh_metrics().phase(RefreshPhase::Animation).calls,
        before
    );
}
#[test]
fn profiling_is_opt_in_and_reset_preserves_enabled_state() {
    let mut host = host(100);
    host.update(WindowEvent::Wake, metrics(), Duration::ZERO)
        .unwrap();
    assert_eq!(host.refresh_metrics().rebuild_requests, 0);
    host.set_profiling(true);
    host.update(WindowEvent::Wake, metrics(), Duration::ZERO)
        .unwrap();
    host.record_presentation(Duration::from_millis(2));
    let stats = host.take_refresh_metrics();
    assert_eq!(
        stats.phase(RefreshPhase::Present).total,
        Duration::from_millis(2)
    );
    assert_eq!(stats.rebuild_requests, 1);
    assert!(host.profiling_enabled());
    assert_eq!(host.refresh_metrics().rebuild_requests, 0);
}

#[test]
fn scoped_updates_coalesce_and_match_full_rebuild_geometry_and_scene() {
    struct Scoped {
        value: usize,
        scoped: bool,
    }
    impl Scoped {
        fn child(&self) -> View {
            column([])
                .style(|s| {
                    s.width = Dimension::Length(100.0 + self.value as f32);
                    s.height = Dimension::Length(20.0);
                })
                .background(zui_render::types::Color::WHITE)
                .build()
                .keyed(1_u64)
        }
    }
    impl ViewApplication for Scoped {
        type Message = ();
        fn view(&self) -> View {
            column([self.child(), column([]).build().keyed(2_u64)]).build()
        }
        fn view_update(
            &self,
            tree: &zui_desktop::app::ViewContext<'_>,
        ) -> zui_desktop::app::ViewUpdate {
            if self.scoped {
                zui_desktop::app::ViewUpdate::Subtree {
                    root: tree.children(tree.root()).unwrap()[0],
                    view: self.child(),
                }
            } else {
                zui_desktop::app::ViewUpdate::Root(self.view())
            }
        }
        fn update(&mut self, event: WindowEvent, _: WindowMetrics, _: Duration) -> ViewAction {
            if event == WindowEvent::Wake {
                self.value += 1;
                ViewAction::rebuild()
            } else {
                ViewAction::default()
            }
        }
    }
    let make = |scoped| {
        WidgetHost::new(
            Scoped { value: 0, scoped },
            zui_desktop::layout::TaffyLayout::default(),
            ParleyText::default(),
            Default::default(),
        )
        .unwrap()
    };
    let mut full = make(false);
    let mut scoped = make(true);
    let mut full_scene = zui_render::paint::Scene::new();
    let mut scoped_scene = zui_render::paint::Scene::new();
    full.draw(&mut full_scene, metrics(), Duration::ZERO)
        .unwrap();
    scoped
        .draw(&mut scoped_scene, metrics(), Duration::ZERO)
        .unwrap();
    scoped.set_profiling(true);
    for host in [&mut full, &mut scoped] {
        host.update_batch(vec![WindowEvent::Wake; 32], metrics(), Duration::ZERO)
            .unwrap();
    }
    full.draw(&mut full_scene, metrics(), Duration::ZERO)
        .unwrap();
    scoped
        .draw(&mut scoped_scene, metrics(), Duration::ZERO)
        .unwrap();
    assert_eq!(full_scene.commands(), scoped_scene.commands());
    assert_eq!(scoped.refresh_metrics().phase(RefreshPhase::View).calls, 1);
    assert_eq!(scoped.refresh_metrics().coalesced_rebuilds, 31);
    let child = scoped.tree().children(scoped.tree().root()).unwrap()[0];
    assert_eq!(
        scoped.tree().layout_box(child).unwrap().bounds.size.width,
        132.0
    );
}

#[test]
fn independent_reactive_regions_commit_together_without_rebuilding_the_root() {
    use std::cell::Cell;
    use zui_core::state::Property;
    use zui_desktop::app::reactive::{Component, ReactiveApplication, Region};
    struct Panels {
        width: Property<u32>,
        regions: [Region; 2],
        root_builds: Cell<u32>,
    }
    impl Component for Panels {
        fn view(&self) -> View {
            self.root_builds.set(self.root_builds.get() + 1);
            column(self.regions.iter().map(Region::view)).build()
        }
    }
    let app = ReactiveApplication::new(|scope, _| {
        let width = scope.property(10_u32);
        let regions = std::array::from_fn(|index| {
            let width = width.clone();
            Region::new(move || {
                let width = width.get();
                column([])
                    .keyed(if width == 0 { 0 } else { index as u64 })
                    .style(|s| {
                        s.width = Dimension::Length((width + index as u32) as f32);
                    })
                    .build()
            })
        });
        Panels {
            width,
            regions,
            root_builds: Cell::new(0),
        }
    });
    let mut host = WidgetHost::new(
        app,
        zui_desktop::layout::TaffyLayout::default(),
        ParleyText::default(),
        Default::default(),
    )
    .unwrap();
    let children = host.tree().children(host.tree().root()).unwrap().to_vec();
    host.model().component().width.set(40).unwrap();
    host.draw(
        &mut zui_render::paint::Scene::new(),
        metrics(),
        Duration::ZERO,
    )
    .unwrap();
    assert_eq!(host.model().component().root_builds.get(), 1);
    for (index, &child) in children.iter().enumerate() {
        assert_eq!(
            host.tree().layout_box(child).unwrap().bounds.size.width,
            40.0 + index as f64
        );
    }
    // An invalid second proposal must leave both previous regions mounted.
    host.model().component().width.set(0).unwrap();
    assert!(
        host.draw(
            &mut zui_render::paint::Scene::new(),
            metrics(),
            Duration::ZERO
        )
        .is_err()
    );
    assert_eq!(host.tree().children(host.tree().root()).unwrap(), children);
    host.model().component().width.set(50).unwrap();
    host.draw(
        &mut zui_render::paint::Scene::new(),
        metrics(),
        Duration::ZERO,
    )
    .unwrap();
    assert_eq!(host.model().component().root_builds.get(), 2);
    assert_eq!(
        host.tree()
            .layout_box(children[1])
            .unwrap()
            .bounds
            .size
            .width,
        51.0
    );
}
