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
    let mut host = Desktop::reactive(|ui| {
        let edits = ui.field(true);
        let flag = ui.enabled_by(&edits).field(false);
        assert!(
            state
                .set((flag.source().clone(), edits.source().clone()))
                .is_ok()
        );
        let count = builds.clone();
        let display = flag.display(move |value| {
            count.set(count.get() + 1);
            value.to_string()
        });
        ui.column(
            [
                flag.checkbox("Enabled"),
                flag.switch(),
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
    let mut host = Desktop::reactive(|ui| {
        let flag = ui.field(false);
        assert!(state.set(flag.source().clone()).is_ok());
        flag.switch()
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
                selection.segmented(&choices),
                selection.list(&choices),
                selection
                    .tabs(&choices, |id| ui.text(id.to_string()))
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
    let mut host = Desktop::reactive(|ui| {
        let changes = log.clone();
        let submits = log.clone();
        ui.field(String::new())
            .on_change(move |_, value| {
                changes.borrow_mut().push(format!("changed {value}"));
            })
            .on_submit(move |_, value| {
                submits.borrow_mut().push(format!("submit {value}"));
            })
            .text_input("Search")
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

#[test]
fn cloned_fields_share_routes_and_buttons_apply_to_latest_value() {
    use std::{
        cell::{OnceCell, RefCell},
        rc::Rc,
    };
    let changes = Rc::new(RefCell::new(Vec::new()));
    let source = OnceCell::new();
    let mut host = Desktop::reactive(|ui| {
        let log = changes.clone();
        let flag = ui
            .field(false)
            .on_change(move |_, value| log.borrow_mut().push(value));
        assert!(source.set(flag.source().clone()).is_ok());
        ui.column(
            [
                flag.switch(),
                flag.clone().switch(),
                flag.button("Reset", |_| false),
                flag.button("Toggle", |v| !v),
            ],
            4.,
        )
    })
    .font(font())
    .unwrap()
    .size(320., 200.)
    .host()
    .unwrap();
    toggle_next(&mut host);
    toggle_next(&mut host);
    toggle_next(&mut host);
    source.get().unwrap().set(true).unwrap();
    toggle_next(&mut host);
    assert!(!source.get().unwrap().get());
    assert_eq!(*changes.borrow(), [true, false, false]);
    assert_eq!(host.model().pending_refresh().subscriptions, 3);
}

#[test]
fn reactive_selection_is_shared_across_three_editors() {
    use std::{cell::RefCell, rc::Rc};
    let changes = Rc::new(RefCell::new(Vec::new()));
    let mut host = Desktop::reactive(|ui| {
        let log = changes.clone();
        let field = ui
            .field(10_u64)
            .on_change(move |_, id| log.borrow_mut().push(id));
        let choices = [(10, "Ten"), (40, "Forty"), (90, "Ninety")];
        assert!(
            field
                .tabs([(10, "A", ui.heading("A")), (10, "B", ui.heading("B"))])
                .is_err()
        );
        assert!(field.tabs([(90, "A", ui.heading("A"))]).is_err());
        let tabs = field
            .tabs(choices.map(|(id, title)| (id, title, ui.heading(title))))
            .unwrap();
        ui.column([field.segmented(&choices), field.list(&choices), tabs], 0.)
    })
    .font(font())
    .unwrap()
    .size(320., 200.)
    .host()
    .unwrap();
    for arrow in [Key::ArrowRight, Key::ArrowDown, Key::ArrowLeft] {
        key(&mut host, Key::Tab, true);
        key(&mut host, Key::Tab, false);
        key(&mut host, arrow.clone(), true);
        key(&mut host, arrow, false);
    }
    assert_eq!(*changes.borrow(), [40, 90, 40]);
    assert_eq!(host.model().pending_refresh().subscriptions, 3);
}

#[test]
fn tab_header_recovers_from_external_unknown_selection() {
    let source = std::cell::OnceCell::new();
    let mut host = Desktop::reactive(|ui| {
        let field = ui.field(10_u64);
        assert!(source.set(field.source().clone()).is_ok());
        field
            .tabs([(10, "A", ui.heading("A")), (20, "B", ui.heading("B"))])
            .unwrap()
    })
    .font(font())
    .unwrap()
    .size(320., 200.)
    .host()
    .unwrap();
    let selection = source.get().unwrap();
    selection.set(99).unwrap();
    for code in [Key::Tab, Key::ArrowRight] {
        key(&mut host, code.clone(), true);
        key(&mut host, code, false);
    }
    assert!(matches!(selection.get(), 10 | 20));
}
