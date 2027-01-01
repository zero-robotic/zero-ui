use super::*;
use std::sync::Arc;
use zui::{desktop::MessageApplication, theme::Theme, ui::MessageRoutes};
#[test]
fn pause_adjust_resume_updates_history_and_all_dashboard_components() {
    let mut text = zui_desktop::text::ParleyText::default();
    let families = text
        .register_font(Arc::from(
            include_bytes!("../../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let mut model = Demo::new().unwrap();
    let metrics = WindowMetrics {
        extent: zui::types::Extent::new(1100, 800),
        scale: 1.0,
        occluded: false,
    };
    model.set_active(true, Duration::ZERO);
    model.update(WindowEvent::Resumed, metrics, Duration::ZERO);
    let routes = MessageRoutes::default();
    let view = |model: &Demo| routes.view(&Theme::dashboard(), &families, |ui| model.view(ui));
    let mut tree = zui_core::tree::Tree::from_view(view(&model), Default::default()).unwrap();
    for message in [Message::Running(false), Message::Bias(20.0)] {
        assert!(model.message(message).rebuild);
        tree.reconcile(view(&model)).unwrap();
        for size in [Size::new(1100.0, 800.0), Size::new(480.0, 640.0)] {
            tree.layout_with_text(
                &mut zui_desktop::layout::TaffyLayout::default(),
                &mut text,
                size,
            )
            .unwrap();
            tree.scene().unwrap().validate(Default::default()).unwrap();
        }
    }
    assert!(!model.running);
    assert_eq!(model.next, None);
    assert_eq!(model.value, sample(15) + 20.0);
    assert_eq!(model.history.len(), 17);
    model.update(WindowEvent::Wake, metrics, Duration::from_secs(1));
    assert_eq!(model.history.len(), 17);
    model.message(Message::Running(!model.running));
    assert!(model.running);
    model.update(WindowEvent::Wake, metrics, Duration::from_secs(1));
    model.update(WindowEvent::Wake, metrics, Duration::from_secs(1) + PERIOD);
    assert_eq!(model.history.len(), 18);
    assert_eq!(model.value, sample(16) + 20.0);
}

#[test]
fn leaving_page_stops_sampling_and_reentry_respects_pause() {
    let mut model = Demo::new().unwrap();
    let metrics = WindowMetrics {
        extent: zui::types::Extent::new(800, 600),
        scale: 1.0,
        occluded: false,
    };
    model.set_active(true, Duration::ZERO);
    model.update(WindowEvent::Wake, metrics, PERIOD);
    let count = model.ticks;
    model.set_active(false, PERIOD);
    assert!(model.response(false).window.wake_at.is_none());
    model.update(WindowEvent::Wake, metrics, Duration::from_secs(20));
    assert_eq!(model.ticks, count);
    model.set_active(true, Duration::from_secs(20));
    model.update(WindowEvent::Wake, metrics, Duration::from_secs(20) + PERIOD);
    assert_eq!(model.ticks, count + 1);
    model.message(Message::Running(false));
    model.set_active(false, Duration::from_secs(21));
    model.set_active(true, Duration::from_secs(22));
    assert!(model.next.is_none());
    model.update(WindowEvent::Wake, metrics, Duration::from_secs(23));
    assert_eq!(model.ticks, count + 1);
}

use zui::app::Application;
use zui::paint::Scene;
use zui::platform::{InputEvent, Key, KeyInput};
use zui::types::Extent;
use zui_desktop::app::WidgetHost;
fn metrics() -> WindowMetrics {
    WindowMetrics {
        extent: Extent::new(800, 480),
        scale: 1.0,
        occluded: false,
    }
}
#[test]
fn sampling_deadlines_pause_resume_occlusion_and_late_events_are_bounded() {
    let mut model = Demo::new().unwrap();
    let metrics = metrics();
    model.set_active(true, Duration::ZERO);
    let action = model.update(WindowEvent::Resumed, metrics, Duration::ZERO);
    assert_eq!(action.window.wake_at, Some(PERIOD));
    assert!(
        !model
            .update(WindowEvent::Wake, metrics, Duration::from_millis(249))
            .rebuild
    );
    assert_eq!(model.ticks, 16);
    assert!(model.update(WindowEvent::Wake, metrics, PERIOD).rebuild);
    assert_eq!(model.ticks, 17);
    let late = Duration::from_secs(3600);
    let action = model.update(WindowEvent::Wake, metrics, late);
    assert_eq!(action.window.wake_at, Some(late + PERIOD));
    assert_eq!(model.history.len(), CAPACITY);
    assert_eq!(
        model.history.iter().filter(Option::is_none).count(),
        CAPACITY - 1
    );
    assert_eq!(model.ticks, 18);
    let old = model.series.clone();
    assert!(
        model
            .message(Message::Running(!model.running))
            .window
            .wake_at
            .is_none()
    );
    assert!(
        !model
            .update(WindowEvent::Wake, metrics, late + PERIOD)
            .rebuild
    );
    assert_eq!(model.series, old);
    assert_eq!(
        model
            .message(Message::Running(!model.running))
            .window
            .wake_at,
        Some(Duration::ZERO)
    );
    let now = late + Duration::from_secs(30);
    assert_eq!(
        model.update(WindowEvent::Wake, metrics, now).window.wake_at,
        Some(now + PERIOD)
    );
    assert_eq!(model.ticks, 18);
    model.update(WindowEvent::Occluded(true), metrics, now);
    assert!(
        model
            .update(WindowEvent::Wake, metrics, now + PERIOD)
            .window
            .wake_at
            .is_none()
    );
    assert_eq!(model.ticks, 18);
    assert_eq!(
        model
            .update(WindowEvent::Resumed, metrics, now + PERIOD)
            .window
            .wake_at,
        Some(now + PERIOD * 2)
    );
}
#[test]
fn host_button_round_trip_keeps_focus_and_resized_dashboard_lays_out() {
    let mut text = zui_desktop::text::ParleyText::default();
    let families = text
        .register_font(Arc::from(
            include_bytes!("../../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let mut host = WidgetHost::new(
        {
            let mut model = Demo::new().unwrap();
            model.set_active(true, Duration::ZERO);
            MessageApplication::new(
                model,
                Theme::dashboard(),
                families,
                |model: &mut Demo, message| {
                    model.message(message);
                },
                Demo::view,
            )
            .on_window_event(Demo::update)
        },
        zui_desktop::layout::TaffyLayout::default(),
        text,
        Default::default(),
    )
    .unwrap();
    let metrics = metrics();
    host.update(WindowEvent::Resumed, metrics, Duration::ZERO)
        .unwrap();
    let key = |key| {
        WindowEvent::Input(InputEvent::Key(KeyInput {
            key,
            pressed: true,
            repeat: false,
            text: None,
            modifiers: Default::default(),
        }))
    };
    // The slider and switch precede the pause button.
    host.update(key(Key::Tab), metrics, Duration::ZERO).unwrap();
    host.update(key(Key::Tab), metrics, Duration::ZERO).unwrap();
    host.update(key(Key::Tab), metrics, Duration::ZERO).unwrap();
    let button = host.tree().focused();
    assert!(button.is_some());
    host.update(key(Key::Enter), metrics, Duration::ZERO)
        .unwrap();
    host.draw(&mut Scene::new(), metrics, Duration::ZERO)
        .unwrap();
    assert!(!host.model().state().running);
    assert_eq!(host.tree().focused(), button);
    let ticks = host.model().state().ticks;
    host.update(WindowEvent::Wake, metrics, Duration::from_secs(1))
        .unwrap();
    assert_eq!(host.model().state().ticks, ticks);
    host.update(key(Key::Enter), metrics, Duration::from_secs(1))
        .unwrap();
    host.update(WindowEvent::Wake, metrics, Duration::from_secs(1))
        .unwrap();
    host.update(WindowEvent::Wake, metrics, Duration::from_millis(1250))
        .unwrap();
    assert_eq!(host.model().state().ticks, ticks + 1);
    let narrow = WindowMetrics {
        extent: Extent::new(320, 260),
        ..metrics
    };
    host.draw(&mut Scene::new(), narrow, Duration::from_millis(1250))
        .unwrap();
    assert_eq!(host.tree().focused(), button);
}
