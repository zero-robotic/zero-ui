#![cfg(feature = "desktop")]

use std::time::Duration;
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

fn switch(field: &impl EditField<Value = bool>, theme: &Theme) -> View {
    field.editor(|value, id| SwitchView::themed(theme, value, id))
}

fn key(host: &mut impl Application, code: Key, pressed: bool) {
    host.update(
        WindowEvent::Input(InputEvent::Key(KeyInput {
            key: code,
            pressed,
            repeat: false,
            text: None,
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
