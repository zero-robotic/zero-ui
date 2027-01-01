#![cfg(feature = "desktop")]

use std::{sync::Arc, time::Duration};

use zui::{
    app::{
        Application,
        reactive::{Component, FormField, FormSession, ReactiveApplication, ReactiveField},
    },
    desktop::DesktopHost,
    platform::{InputEvent, Key, KeyInput, WindowEvent, WindowMetrics},
    prelude::*,
    types::Extent,
    widgets::{SwitchView, column},
};

fn font() -> Arc<[u8]> {
    Arc::from(include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice())
}

fn switch(field: &impl EditField<Value = bool>, theme: &Theme) -> View {
    field.editor(|value, id| SwitchView::themed(theme, value, id))
}

fn key(host: &mut impl Application, code: Key, pressed: bool) {
    let text = match &code {
        Key::Character(s) if pressed => Some(s.clone()),
        _ => None,
    };
    host.update(
        WindowEvent::Input(InputEvent::Key(KeyInput {
            key: code,
            pressed,
            repeat: false,
            text,
            modifiers: Default::default(),
        })),
        WindowMetrics {
            extent: Extent::new(320, 200),
            scale: 1.0,
            occluded: false,
        },
        Duration::ZERO,
    )
    .unwrap();
}

fn toggle_next(host: &mut impl Application) {
    key(host, Key::Tab, true);
    key(host, Key::Tab, false);
    key(host, Key::Space, true);
    key(host, Key::Space, false);
}

#[test]
fn repeated_child_components_deliver_to_their_own_fields() {
    enum Change {
        First(bool),
        Second(bool),
    }
    let mut host = Desktop::application([false; 2])
        .update(|state, change| match change {
            Change::First(value) => state[0] = value,
            Change::Second(value) => state[1] = value,
        })
        .view(|state, ui| {
            column([
                ui.map(Change::First, |child| {
                    switch(&child.field(state[0], |v| v), child.theme())
                }),
                ui.map(Change::Second, |child| {
                    switch(&child.field(state[1], |v| v), child.theme())
                }),
            ])
            .build()
        })
        .host()
        .unwrap();
    toggle_next(&mut host);
    assert_eq!(host.model().state(), &[true, false]);
    toggle_next(&mut host);
    assert_eq!(host.model().state(), &[true, true]);
}

#[test]
fn the_same_view_edits_a_form_draft_and_reuses_its_subscription() {
    struct Settings {
        session: FormSession<bool>,
        field: ReactiveField<Self, FormField<bool, bool>>,
    }
    impl Component for Settings {
        fn view(&self) -> View {
            column([
                switch(&self.field, &Theme::dark()),
                switch(&self.field, &Theme::dark()),
            ])
            .build()
        }
    }
    let app = ReactiveApplication::new(|scope, events| {
        let session = FormSession::new(scope, false);
        let field = events.field(&session.field(|v| v, |v| v));
        Settings { session, field }
    });
    let mut host = Desktop::default().host(app).unwrap();
    toggle_next(&mut host);
    assert!(host.model().component().session.draft());
    toggle_next(&mut host);
    assert!(!host.model().component().session.draft());
    assert_eq!(host.model().pending_refresh().subscriptions, 1);
}

#[test]
fn fallible_editors_preserve_the_source_value_and_their_build_error() {
    use zui::ui::MessageRoutes;
    use zui::widgets::{InvalidStepperValue, NumericRange, StepperView};
    let routes = MessageRoutes::<f64>::default();
    let range = NumericRange::new(0.0, 1.0, 0.1).unwrap();
    routes.view(&Theme::dark(), &[], |ui| {
        let field = ui.field(2.0, |v| v);
        let result =
            field.try_editor(|_, id| StepperView::themed(ui.theme(), Vec::new(), 0.0, range, id));
        assert!(matches!(result, Err(InvalidStepperValue)));
        ui.text("invalid value")
    });
}

#[test]
fn reactive_window_tracks_controls_independently_and_reuses_subscriptions() {
    use std::{cell::Cell, rc::Rc};
    let state = std::cell::OnceCell::new();
    let builds = Rc::new(Cell::new(0));
    let mut host = Desktop::reactive(|scope, ui| {
        let flag = scope.property(false);
        let edits = scope.property(true);
        assert!(state.set((flag.clone(), edits.clone())).is_ok());
        let count = builds.clone();
        let display = ui.display(&flag, move |value| {
            count.set(count.get() + 1);
            value.to_string()
        });
        let editors = ui.disabled_when(move || !edits.get());
        ui.column(
            [
                editors.checkbox("Enabled", &flag),
                editors.switch(&flag),
                ui.button("Reset", move |_| {
                    flag.set(false).unwrap();
                }),
                display,
            ],
            4.,
        )
    })
    .font(font())
    .unwrap()
    .size(320., 200.)
    .host()
    .unwrap();
    let (flag, edits) = state.get().unwrap();
    assert_eq!(host.model().pending_refresh().subscriptions, 3);
    toggle_next(&mut host);
    assert!(flag.get());
    toggle_next(&mut host);
    assert!(!flag.get());
    flag.set(true).unwrap();
    let pending = host.model().pending_refresh();
    assert!(pending.root.is_empty());
    assert_eq!(pending.regions.len(), 3);
    toggle_next(&mut host);
    assert!(!flag.get());
    // Flush the preceding button action before checking an independent edit.
    key(&mut host, Key::Space, false);
    assert!(host.model().pending_refresh().regions.is_empty());
    let previous = builds.get();
    edits.set(false).unwrap();
    assert_eq!(host.model().pending_refresh().regions.len(), 2);
    key(&mut host, Key::Tab, true);
    assert_eq!(builds.get(), previous);
    assert_eq!(host.model().pending_refresh().subscriptions, 3);
}

#[test]
fn reactive_single_control_can_refresh_at_the_root() {
    let state = std::cell::OnceCell::new();
    let mut host = Desktop::reactive(|scope, ui| {
        let flag = scope.property(false);
        assert!(state.set(flag.clone()).is_ok());
        ui.switch(&flag)
    })
    .host()
    .unwrap();
    toggle_next(&mut host);
    assert!(state.get().unwrap().get());
    assert_eq!(host.model().pending_refresh().subscriptions, 1);
}

#[test]
fn tabs_list_and_segments_share_business_ids_and_emit_one_message_per_edit() {
    let mut host = Desktop::application((10_u64, 0))
        .font(font())
        .unwrap()
        .update(|state, id| {
            state.0 = id;
            state.1 += 1;
        })
        .view(|state, ui| {
            let selection = ui.field(state.0, std::convert::identity);
            let choices = [(10, "Ten"), (40, "Forty"), (90, "Ninety")];
            column([
                ui.segmented(&selection, &choices),
                ui.list(&selection, &choices),
                ui.tabs(&selection, &choices, |id| ui.text(id.to_string()))
                    .unwrap(),
            ])
            .build()
        })
        .host()
        .unwrap();
    for (arrow, expected) in [
        (Key::ArrowRight, (40, 1)),
        (Key::ArrowDown, (90, 2)),
        (Key::ArrowLeft, (40, 3)),
    ] {
        key(&mut host, Key::Tab, true);
        key(&mut host, Key::Tab, false);
        key(&mut host, arrow.clone(), true);
        key(&mut host, arrow, false);
        assert_eq!(*host.model().state(), expected);
    }
}

#[test]
fn typing_and_submitting_do_not_duplicate_edits_or_subscriptions() {
    use std::{cell::RefCell, rc::Rc};
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut host = Desktop::reactive(|scope, ui| {
        let changes = log.clone();
        let submits = log.clone();
        let input = ui.on_change(&scope.property(String::new()), move |value| {
            changes.borrow_mut().push(format!("changed {value}"));
        });
        ui.text_input_on_submit(&input, "Search", move |_, value| {
            submits.borrow_mut().push(format!("submit {value}"));
        })
    })
    .font(font())
    .unwrap()
    .host()
    .unwrap();
    for code in [
        Key::Tab,
        Key::Character("a".into()),
        Key::Character("b".into()),
        Key::Enter,
    ] {
        key(&mut host, code.clone(), true);
        key(&mut host, code, false);
    }
    assert_eq!(*log.borrow(), ["changed a", "changed ab", "submit ab"]);
    assert_eq!(host.model().pending_refresh().subscriptions, 1);
}
