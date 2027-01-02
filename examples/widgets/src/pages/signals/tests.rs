use super::*;
use std::{cell::OnceCell, sync::Arc, time::Duration};
use zui::{
    app::Application,
    desktop::{Desktop, DesktopHost},
    platform::{InputEvent, Key, KeyInput, WindowEvent, WindowMetrics},
    types::Extent,
};

#[test]
fn input_filters_submissions_and_reconnects_the_optional_counter() {
    let state = OnceCell::new();
    let mut host = Desktop::reactive(|ui| {
        let sample = ui.state("initial".to_owned());
        assert!(state.set(sample.clone()).is_ok());
        view(ui, &sample)
    })
    .font(Arc::from(
        include_bytes!("../../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
    ))
    .unwrap()
    .host()
    .unwrap();
    let sample = state.get().unwrap();
    let metrics = WindowMetrics {
        extent: Extent::new(770, 550),
        scale: 1.,
        occluded: false,
    };
    let mut send = |key: Key| {
        let text = match &key {
            Key::Character(text) => Some(text.clone()),
            _ => None,
        };
        let mut changed = 0;
        for pressed in [true, false] {
            host.update(
                WindowEvent::Input(InputEvent::Key(KeyInput {
                    key: key.clone(),
                    pressed,
                    text: if pressed { text.clone() } else { None },
                    repeat: false,
                    modifiers: Default::default(),
                })),
                metrics,
                Duration::ZERO,
            )
            .unwrap();
            changed = changed.max(host.model().pending_refresh().regions.len());
        }
        changed
    };
    send(Key::Tab);
    send(Key::Character("  ".into()));
    send(Key::Enter);
    assert_eq!(sample.get(), "initial");
    send(Key::Character("中文  ".into()));
    let with_counter = send(Key::Enter);
    assert_eq!(sample.get(), "中文");
    for (next, visible) in [("隐藏", false), ("重开", true)] {
        send(Key::Tab);
        send(Key::Tab);
        send(Key::Space);
        send(Key::Tab);
        send(Key::Character(next.into()));
        let changed = send(Key::Enter);
        assert_eq!(sample.get(), next);
        assert_eq!(changed + usize::from(!visible), with_counter);
    }
    send(Key::Character("待清空".into()));
    send(Key::Tab);
    send(Key::Space);
    send(Key::Tab);
    send(Key::Tab);
    send(Key::Enter);
    assert_eq!(sample.get(), "重开");
}
