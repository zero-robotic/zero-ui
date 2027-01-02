use super::*;
use std::{sync::Arc, time::Duration};
use zui::{
    app::Application,
    desktop::DesktopHost,
    paint::Scene,
    platform::{InputEvent, Key, KeyInput, WindowEvent, WindowMetrics},
    types::Extent,
};

#[test]
fn reactive_counter_activates_with_the_keyboard_draws_and_closes() {
    let state = std::cell::OnceCell::new();
    let mut host = Desktop::reactive(|ui| {
        let count = ui.state(0);
        assert!(state.set(count.clone()).is_ok());
        counter(ui, count)
    })
    .font(Arc::from(
        include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
    ))
    .unwrap()
    .host()
    .unwrap();
    let metrics = WindowMetrics {
        extent: Extent::new(360, 180),
        scale: 1.0,
        occluded: false,
    };
    let key = |key, pressed| {
        WindowEvent::Input(InputEvent::Key(KeyInput {
            key,
            pressed,
            repeat: false,
            text: None,
            modifiers: Default::default(),
        }))
    };
    host.update(key(Key::Tab, true), metrics, Duration::ZERO)
        .unwrap();
    assert!(host.view_context().focused().is_some());
    host.update(key(Key::Space, true), metrics, Duration::ZERO)
        .unwrap();
    assert!(
        host.update(key(Key::Space, false), metrics, Duration::ZERO)
            .unwrap()
            .redraw
    );
    assert_eq!(state.get().unwrap().get(), 1);
    host.update(key(Key::Space, true), metrics, Duration::ZERO)
        .unwrap();
    host.update(key(Key::Space, false), metrics, Duration::ZERO)
        .unwrap();
    assert_eq!(state.get().unwrap().get(), 2);
    let mut scene = Scene::new();
    host.draw_frame(&mut scene, metrics, Duration::ZERO, None)
        .unwrap();
    scene.validate(Default::default()).unwrap();
    #[cfg(feature = "skia")]
    {
        use zui::render::{Frame, OffscreenRenderer};
        let frame = Frame {
            extent: metrics.extent,
            scale: metrics.scale,
            background: host.background(),
        };
        let pixels = zui::render::SkiaRenderer::new(Default::default())
            .render(&scene, frame)
            .unwrap();
        assert!(
            pixels
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p != &pixels.pixels()[..4])
        );
    }
    assert!(
        host.update(WindowEvent::CloseRequested, metrics, Duration::ZERO)
            .unwrap()
            .exit
    );
}
