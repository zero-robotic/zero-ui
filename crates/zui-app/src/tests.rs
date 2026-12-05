use super::*;
use std::error::Error;

struct FailingApplication;
impl Application for FailingApplication {
    fn update(
        &mut self,
        _: WindowEvent,
        _: WindowMetrics,
        _: Duration,
    ) -> Result<WindowAction, ApplicationError> {
        Err(std::io::Error::other("input failed").into())
    }
    fn draw(
        &mut self,
        _: &mut Scene,
        _: WindowMetrics,
        _: Duration,
    ) -> Result<(), ApplicationError> {
        Err(std::io::Error::other("preparation failed").into())
    }
}
struct MustNotPresent;
impl Presenter for MustNotPresent {
    fn present(&mut self, _: &Scene, _: Frame) -> Result<Presentation, PlatformError> {
        panic!("failed application frame must never be presented")
    }
}
#[test]
fn failed_draw_returns_original_error_without_presenting() {
    let mut driver = Driver {
        application: FailingApplication,
        backend: Backend::Cpu,
        limits: Default::default(),
        glyph_stats: Default::default(),
        window: None,
        presenter: Some(Box::new(MustNotPresent)),
        scene: Scene::new(),
        wake: Default::default(),
        ime: Default::default(),
        input_available: true,
    };
    let error = driver
        .event(
            WindowEvent::RedrawRequested,
            WindowMetrics {
                extent: zui_types::Extent::new(100, 100),
                scale: 1.0,
                occluded: false,
            },
            Duration::ZERO,
        )
        .unwrap_err();
    assert_eq!(error.source().unwrap().to_string(), "preparation failed");
    assert!(
        error
            .source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .is_some()
    );
}

#[test]
fn failed_update_preserves_error_source() {
    let mut driver = Driver {
        application: FailingApplication,
        backend: Backend::Cpu,
        limits: Default::default(),
        glyph_stats: Default::default(),
        window: None,
        presenter: Some(Box::new(MustNotPresent)),
        scene: Scene::new(),
        wake: Default::default(),
        ime: Default::default(),
        input_available: true,
    };
    let error = driver
        .event(
            WindowEvent::Focused(true),
            WindowMetrics {
                extent: zui_types::Extent::new(100, 100),
                scale: 1.0,
                occluded: false,
            },
            Duration::ZERO,
        )
        .unwrap_err();
    assert_eq!(error.source().unwrap().to_string(), "input failed");
    assert!(
        error
            .source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .is_some()
    );
}

#[test]
fn driver_disables_ime_on_focus_loss_hidden_frames_errors_and_disconnect() {
    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
    };
    use std::sync::Mutex;
    use zui_platform::{ImeRequest, ImeSessionId};
    use zui_types::{Extent, Rect, Size};
    struct Window {
        log: Mutex<Vec<ime::Command>>,
    }
    impl HasWindowHandle for Window {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            Err(HandleError::Unavailable)
        }
    }
    impl HasDisplayHandle for Window {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Err(HandleError::Unavailable)
        }
    }
    impl NativeWindow for Window {
        fn metrics(&self) -> WindowMetrics {
            WindowMetrics {
                extent: Extent::new(200, 100),
                scale: 1.0,
                occluded: false,
            }
        }
        fn request_redraw(&self) {}
        fn request_size(&self, _: Size) {}
        fn set_title(&self, _: &str) {}
        fn set_ime_enabled(&self, value: bool) {
            self.log.lock().unwrap().push(ime::Command::Enabled(value));
        }
        fn set_ime_cursor_area(&self, value: Rect) {
            self.log
                .lock()
                .unwrap()
                .push(ime::Command::CursorArea(value));
        }
        fn pre_present_notify(&self) {}
    }
    struct App {
        request: ImeRequest,
        fail: bool,
    }
    impl Application for App {
        fn ime_request(&self) -> Option<ImeRequest> {
            Some(self.request)
        }
        fn update(
            &mut self,
            _: WindowEvent,
            _: WindowMetrics,
            _: Duration,
        ) -> Result<WindowAction, ApplicationError> {
            Ok(WindowAction::default())
        }
        fn draw(
            &mut self,
            _: &mut Scene,
            _: WindowMetrics,
            _: Duration,
        ) -> Result<(), ApplicationError> {
            if self.fail {
                Err(std::io::Error::other("failed frame").into())
            } else {
                Ok(())
            }
        }
    }
    let window = Arc::new(Window {
        log: Mutex::new(Vec::new()),
    });
    let metrics = window.metrics();
    let area = Rect::new(20.0, 10.0, 1.0, 24.0);
    let mut driver = Driver {
        application: App {
            request: ImeRequest {
                session: ImeSessionId {
                    owner: 1,
                    generation: 0,
                },
                cursor_area: area,
            },
            fail: false,
        },
        backend: Backend::Cpu,
        limits: Default::default(),
        glyph_stats: Default::default(),
        window: Some(window.clone()),
        presenter: None,
        scene: Scene::new(),
        wake: Default::default(),
        ime: Default::default(),
        input_available: true,
    };
    driver
        .event(WindowEvent::RedrawRequested, metrics, Duration::ZERO)
        .unwrap();
    assert_eq!(
        *window.log.lock().unwrap(),
        [ime::Command::CursorArea(area), ime::Command::Enabled(true)]
    );
    window.log.lock().unwrap().clear();
    driver
        .event(WindowEvent::Focused(false), metrics, Duration::ZERO)
        .unwrap();
    driver
        .event(WindowEvent::RedrawRequested, metrics, Duration::ZERO)
        .unwrap();
    assert_eq!(*window.log.lock().unwrap(), [ime::Command::Enabled(false)]);
    driver
        .event(WindowEvent::Focused(true), metrics, Duration::ZERO)
        .unwrap();
    window.log.lock().unwrap().clear();
    driver
        .event(
            WindowEvent::RedrawRequested,
            WindowMetrics {
                occluded: true,
                ..metrics
            },
            Duration::ZERO,
        )
        .unwrap();
    assert_eq!(*window.log.lock().unwrap(), [ime::Command::Enabled(false)]);
    driver
        .event(WindowEvent::RedrawRequested, metrics, Duration::ZERO)
        .unwrap();
    window.log.lock().unwrap().clear();
    driver.application.fail = true;
    assert!(
        driver
            .event(WindowEvent::RedrawRequested, metrics, Duration::ZERO)
            .is_err()
    );
    assert_eq!(*window.log.lock().unwrap(), [ime::Command::Enabled(false)]);
    driver.application.fail = false;
    driver
        .event(WindowEvent::RedrawRequested, metrics, Duration::ZERO)
        .unwrap();
    window.log.lock().unwrap().clear();
    struct FailedPresenter;
    impl presenter::Presenter for FailedPresenter {
        fn present(&mut self, _: &Scene, _: Frame) -> Result<Presentation, PlatformError> {
            Err(PlatformError::Unsupported("failed presentation"))
        }
    }
    driver.presenter = Some(Box::new(FailedPresenter));
    assert!(matches!(
        driver.event(WindowEvent::RedrawRequested, metrics, Duration::ZERO),
        Err(PlatformError::Unsupported("failed presentation"))
    ));
    assert_eq!(*window.log.lock().unwrap(), [ime::Command::Enabled(false)]);
    driver.presenter = None;
    driver
        .event(WindowEvent::RedrawRequested, metrics, Duration::ZERO)
        .unwrap();
    window.log.lock().unwrap().clear();
    driver.disconnected();
    assert_eq!(*window.log.lock().unwrap(), [ime::Command::Enabled(false)]);
}

#[test]
fn animation_wakes_do_not_consume_business_timers_and_hidden_windows_stop_animation() {
    struct App {
        deadline: Option<Duration>,
        animation_calls: usize,
        business_wakes: usize,
    }
    impl Application for App {
        fn animation_deadline(&self) -> Option<Duration> {
            self.deadline
        }
        fn animate(
            &mut self,
            _: WindowMetrics,
            elapsed: Duration,
        ) -> Result<bool, ApplicationError> {
            self.animation_calls += 1;
            self.deadline = Some(elapsed + Duration::from_millis(500));
            Ok(true)
        }
        fn update(
            &mut self,
            event: WindowEvent,
            _: WindowMetrics,
            _: Duration,
        ) -> Result<WindowAction, ApplicationError> {
            if event == WindowEvent::Wake {
                self.business_wakes += 1;
            }
            Ok(WindowAction {
                wake_at: (event == WindowEvent::Focused(true)).then_some(Duration::from_secs(2)),
                ..Default::default()
            })
        }
        fn draw(
            &mut self,
            _: &mut Scene,
            _: WindowMetrics,
            _: Duration,
        ) -> Result<(), ApplicationError> {
            Ok(())
        }
    }
    let mut driver = Driver {
        application: App {
            deadline: Some(Duration::from_millis(500)),
            animation_calls: 0,
            business_wakes: 0,
        },
        backend: Backend::Cpu,
        limits: Default::default(),
        glyph_stats: Default::default(),
        window: None,
        presenter: None,
        scene: Scene::new(),
        wake: Default::default(),
        ime: Default::default(),
        input_available: true,
    };
    let metrics = WindowMetrics {
        extent: zui_types::Extent::new(100, 100),
        scale: 1.0,
        occluded: false,
    };
    assert_eq!(
        driver
            .event(WindowEvent::Focused(true), metrics, Duration::ZERO)
            .unwrap()
            .wake_at,
        Some(Duration::from_millis(500))
    );
    let tick = driver
        .event(WindowEvent::Wake, metrics, Duration::from_millis(500))
        .unwrap();
    assert!(tick.redraw);
    assert_eq!(tick.wake_at, Some(Duration::from_secs(1)));
    assert_eq!(driver.application.animation_calls, 1);
    assert_eq!(driver.application.business_wakes, 0);
    let hidden = WindowMetrics {
        occluded: true,
        ..metrics
    };
    assert_eq!(
        driver
            .event(
                WindowEvent::Occluded(true),
                hidden,
                Duration::from_millis(750)
            )
            .unwrap()
            .wake_at,
        Some(Duration::from_secs(2))
    );
    assert!(
        !driver
            .event(WindowEvent::Wake, hidden, Duration::from_secs(1))
            .unwrap()
            .redraw
    );
    assert_eq!(driver.application.animation_calls, 1);
    assert_eq!(driver.application.business_wakes, 0);
    driver
        .event(WindowEvent::Wake, hidden, Duration::from_secs(2))
        .unwrap();
    assert_eq!(driver.application.business_wakes, 1);
    assert_eq!(driver.application.animation_calls, 1);
}

#[test]
fn widget_deadline_survives_redraw_and_delivers_once_in_either_event_order() {
    use zui_api::{
        action::{ActionEvent, ActionId, WidgetAction},
        layout::{LayoutBox, LayoutEngine, LayoutError, LayoutTree},
        text::{TextError, TextLayout, TextRequest, TextService},
        view::{View, ViewSpec},
        widget::{AnimationUpdate, Invalidation, PaintContext, Widget},
    };
    use zui_types::{Extent, NodeId, Rect, Size};

    const DEADLINE: Duration = Duration::from_secs(1);
    const BUSINESS_WAKE: Duration = Duration::from_secs(2);

    struct Services;
    impl LayoutEngine for Services {
        fn compute(
            &mut self,
            tree: &mut dyn LayoutTree,
            root: NodeId,
            size: Size,
        ) -> Result<(), LayoutError> {
            tree.set_layout(
                root,
                LayoutBox::new(Rect::new(0.0, 0.0, size.width, size.height)),
            );
            Ok(())
        }
    }
    impl TextService for Services {
        fn layout(&mut self, _: TextRequest<'_>) -> Result<TextLayout, TextError> {
            Err(TextError::ServiceUnavailable)
        }
        fn font_epoch(&self) -> u64 {
            0
        }
    }
    struct Timer(bool);
    impl Widget for Timer {
        fn paint(&self, _: PaintContext, _: &mut zui_paint::Painter<'_>) {}
        fn animate_with_actions(
            &mut self,
            elapsed: Duration,
            actions: &mut Vec<WidgetAction>,
        ) -> AnimationUpdate {
            if self.0 && elapsed >= DEADLINE {
                self.0 = false;
                actions.push(WidgetAction::new(ActionId(1), ()));
            }
            AnimationUpdate {
                next_frame: self.0.then_some(DEADLINE),
                ..Default::default()
            }
        }
    }
    struct TimerView;
    impl ViewSpec for TimerView {
        type Widget = Timer;
        fn build(&self) -> Timer {
            Timer(true)
        }
        fn update(&self, _: &mut Timer) -> Invalidation {
            Invalidation::None
        }
    }
    #[derive(Default)]
    struct Model {
        actions: usize,
        business_wakes: usize,
    }
    impl ViewApplication for Model {
        type Message = ();
        fn view(&self) -> View {
            View::new(TimerView)
        }
        fn update(&mut self, event: WindowEvent, _: WindowMetrics, _: Duration) -> ViewAction {
            if event == WindowEvent::Wake {
                self.business_wakes += 1;
            }
            // Exercise first-frame discovery after a pending reconciliation.
            if event == WindowEvent::Resumed {
                return ViewAction::rebuild();
            }
            ViewAction::default()
        }
        fn action(&mut self, _: &ActionEvent, _: &ViewContext<'_>) -> ViewAction {
            self.actions += 1;
            ViewAction {
                rebuild: true,
                window: WindowAction {
                    wake_at: Some(BUSINESS_WAKE),
                    ..Default::default()
                },
            }
        }
    }
    let metrics = WindowMetrics {
        extent: Extent::new(100, 100),
        scale: 1.0,
        occluded: false,
    };
    for events in [
        [WindowEvent::Wake, WindowEvent::RedrawRequested],
        [WindowEvent::RedrawRequested, WindowEvent::Wake],
    ] {
        let mut driver = Driver {
            application: WidgetHost::new(Model::default(), Services, Services, Default::default())
                .unwrap(),
            backend: Backend::Cpu,
            limits: Default::default(),
            glyph_stats: Default::default(),
            window: None,
            presenter: None,
            scene: Scene::new(),
            wake: Default::default(),
            ime: Default::default(),
            input_available: true,
        };
        driver
            .event(WindowEvent::Resumed, metrics, Duration::ZERO)
            .unwrap();
        for elapsed in [Duration::ZERO, Duration::from_millis(500)] {
            let frame = driver
                .event(WindowEvent::RedrawRequested, metrics, elapsed)
                .unwrap();
            assert_eq!(frame.wake_at, Some(DEADLINE));
            assert!(!frame.redraw);
            assert_eq!(driver.application.model().actions, 0);
        }
        let due = driver.event(events[0].clone(), metrics, DEADLINE).unwrap();
        assert!(due.redraw);
        assert_eq!(due.wake_at, Some(BUSINESS_WAKE));
        let subsequent = driver.event(events[1].clone(), metrics, DEADLINE).unwrap();
        assert!(!subsequent.redraw);
        assert_eq!(subsequent.wake_at, Some(BUSINESS_WAKE));
        assert_eq!(driver.application.model().actions, 1);
        assert_eq!(driver.application.model().business_wakes, 0);
        let business = driver
            .event(WindowEvent::Wake, metrics, BUSINESS_WAKE)
            .unwrap();
        assert_eq!(business.wake_at, None);
        assert_eq!(driver.application.model().actions, 1);
        assert_eq!(driver.application.model().business_wakes, 1);
    }
}
#[test]
fn backend_defaults_to_enabled_renderer_without_consuming_options() {
    #[cfg(all(feature = "cpu", not(feature = "gpu")))]
    let backend = crate::Backend::Cpu;
    #[cfg(any(feature = "gpu", not(feature = "cpu")))]
    let backend = crate::Backend::Gpu;
    assert_eq!(crate::Backend::default(), backend);
    for arguments in [vec![], vec!["--smoke-ms", "1600"], vec!["--widgets"]] {
        let expected: Vec<String> = arguments.into_iter().map(String::from).collect();
        let mut args = expected.clone().into_iter().peekable();
        assert_eq!(crate::Backend::from_args(&mut args), Ok(backend));
        assert_eq!(args.collect::<Vec<_>>(), expected);
    }
}

#[test]
fn explicit_backend_consumes_only_the_selector() {
    for (name, backend) in [("cpu", crate::Backend::Cpu), ("gpu", crate::Backend::Gpu)] {
        let mut args = [name, "--smoke-ms", "1600"]
            .map(String::from)
            .into_iter()
            .peekable();
        assert_eq!(crate::Backend::from_args(&mut args), Ok(backend));
        assert_eq!(args.collect::<Vec<_>>(), ["--smoke-ms", "1600"]);
    }
    let mut args = [String::from("invalid")].into_iter().peekable();
    assert!(crate::Backend::from_args(&mut args).is_err());
    assert_eq!(args.next().as_deref(), Some("invalid"));
}

#[test]
fn external_wake_updates_application_without_consuming_its_timer() {
    #[derive(Default)]
    struct App(Vec<WindowEvent>);
    impl Application for App {
        fn update(
            &mut self,
            event: WindowEvent,
            _: WindowMetrics,
            _: Duration,
        ) -> Result<WindowAction, ApplicationError> {
            self.0.push(event);
            Ok(WindowAction::default())
        }
        fn draw(
            &mut self,
            _: &mut Scene,
            _: WindowMetrics,
            _: Duration,
        ) -> Result<(), ApplicationError> {
            Ok(())
        }
    }
    let mut driver = Driver {
        application: App::default(),
        backend: Backend::Cpu,
        limits: Default::default(),
        glyph_stats: Default::default(),
        window: None,
        presenter: None,
        scene: Scene::new(),
        wake: Default::default(),
        ime: Default::default(),
        input_available: true,
    };
    let deadline = Duration::from_secs(10);
    driver.wake.application_action(WindowAction {
        wake_at: Some(deadline),
        ..Default::default()
    });
    let metrics = WindowMetrics {
        extent: zui_types::Extent::new(100, 100),
        scale: 1.0,
        occluded: false,
    };
    let response = driver
        .event(WindowEvent::ExternalWake, metrics, Duration::from_secs(1))
        .unwrap();
    assert_eq!(driver.application.0, [WindowEvent::ExternalWake]);
    assert_eq!(response.wake_at, Some(deadline));
    driver.event(WindowEvent::Wake, metrics, deadline).unwrap();
    assert_eq!(
        driver.application.0,
        [WindowEvent::ExternalWake, WindowEvent::Wake]
    );
}

#[cfg(any(feature = "cpu", feature = "gpu"))]
#[test]
fn glyph_diagnostics_notify_changes_and_recovery_without_repeating() {
    #[derive(Default)]
    struct App(Vec<usize>);
    impl Application for App {
        fn glyph_preparation_changed(&mut self, stats: &zui_paint::GlyphPreparationStats) {
            self.0.push(stats.placeholder_glyphs);
        }
        fn update(
            &mut self,
            _: WindowEvent,
            _: WindowMetrics,
            _: Duration,
        ) -> Result<WindowAction, ApplicationError> {
            Ok(Default::default())
        }
        fn draw(
            &mut self,
            _: &mut Scene,
            _: WindowMetrics,
            _: Duration,
        ) -> Result<(), ApplicationError> {
            Ok(())
        }
    }
    struct Reports {
        count: usize,
        stats: zui_paint::GlyphPreparationStats,
    }
    impl Presenter for Reports {
        fn present(&mut self, _: &Scene, _: Frame) -> Result<Presentation, PlatformError> {
            self.count += 1;
            self.stats.placeholder_glyphs = usize::from(self.count < 3);
            Ok(Presentation::Presented)
        }
        fn glyph_preparation_stats(&self) -> Option<&zui_paint::GlyphPreparationStats> {
            Some(&self.stats)
        }
    }
    let mut driver = Driver {
        application: App::default(),
        backend: Backend::Cpu,
        limits: Default::default(),
        glyph_stats: Default::default(),
        window: None,
        presenter: Some(Box::new(Reports {
            count: 0,
            stats: Default::default(),
        })),
        scene: Scene::new(),
        wake: Default::default(),
        ime: Default::default(),
        input_available: true,
    };
    let metrics = WindowMetrics {
        extent: zui_types::Extent::new(100, 100),
        scale: 1.,
        occluded: false,
    };
    for _ in 0..4 {
        driver
            .event(WindowEvent::RedrawRequested, metrics, Duration::ZERO)
            .unwrap();
    }
    assert_eq!(driver.application.0, [1, 0]);
}
