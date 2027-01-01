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
                    switch(&child.binding(state[0], |v| v), child.theme())
                }),
                ui.map(Change::Second, |child| {
                    switch(&child.binding(state[1], |v| v), child.theme())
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
        let field = ui.binding(2.0, |v| v);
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
        let edits = ui.state(true);
        let flag = ui.state(false);
        assert!(state.set((flag.clone(), edits.clone())).is_ok());
        let count = builds.clone();
        let display = ui.display(&flag, move |value| {
            count.set(count.get() + 1);
            value.to_string()
        });
        ui.column([
            ui.enabled_by(&edits)
                .checkbox("Enabled")
                .bind(&flag)
                .build(),
            ui.enabled_by(&edits).switch().bind(&flag).build(),
            ui.button("Reset")
                .on_click(move |_| {
                    flag.set(false).unwrap();
                })
                .build(),
            display,
        ])
        .gap(4.)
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
        let flag = ui.state(false);
        assert!(state.set(flag.clone()).is_ok());
        ui.switch().bind(&flag).build()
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
            let selection = ui.binding(state.0, std::convert::identity);
            let choices = [(10, "Ten"), (40, "Forty"), (90, "Ninety")];
            column([
                ui.segmented(&selection, &choices),
                ui.list(&selection, &choices),
                ui.tabs(
                    &selection,
                    &choices,
                    |id| Some(zui::widgets::TabId(id)),
                    |id| ui.text(id.to_string()),
                )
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
        ui.text_input("Search")
            .on_change(move |_, value| {
                changes.borrow_mut().push(format!("changed {value}"));
            })
            .on_submit(move |_, value| {
                submits.borrow_mut().push(format!("submit {value}"));
            })
            .build()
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
fn shared_state_has_distinct_control_routes_and_programmatic_changes() {
    use std::{
        cell::{OnceCell, RefCell},
        rc::Rc,
    };
    let changes = Rc::new(RefCell::new(Vec::new()));
    let source = OnceCell::new();
    let mut host = Desktop::reactive(|ui| {
        let log = changes.clone();
        let flag = ui.state(false);
        assert!(source.set(flag.clone()).is_ok());
        let first = ui.switch().bind(&flag);
        let second = ui.switch().bind(&flag);
        let reset = ui.button("Reset");
        ui.connect(first.value_changed(), move |_, v| {
            log.borrow_mut().push(("changed", v))
        });
        let log = changes.clone();
        ui.connect(second.value_edited(), move |_, v| {
            log.borrow_mut().push(("edited", v))
        });
        ui.connect(reset.clicked().map(|()| false), first.set_value());
        ui.column([
            first.build(),
            second.build(),
            reset.build(),
            ui.button("Toggle")
                .on_click(move |_| {
                    flag.set(!flag.get()).unwrap();
                })
                .build(),
        ])
        .gap(4.)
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
    assert_eq!(
        *changes.borrow(),
        [
            ("changed", true),
            ("edited", false),
            ("changed", false),
            ("changed", true),
            ("changed", false)
        ]
    );
    assert_eq!(host.model().pending_refresh().subscriptions, 4);
}

#[test]
fn reactive_selection_is_shared_across_three_editors() {
    use std::{cell::RefCell, rc::Rc};
    let changes = Rc::new(RefCell::new(Vec::new()));
    let mut host = Desktop::reactive(|ui| {
        let log = changes.clone();
        let field = ui.state(10_u64);
        let choices = [(10, "Ten"), (40, "Forty"), (90, "Ninety")];
        assert!(
            ui.tabs(
                &field,
                [(10, "A", ui.heading("A")), (10, "B", ui.heading("B"))]
            )
            .is_err()
        );
        assert!(ui.tabs(&field, [(90, "A", ui.heading("A"))]).is_err());
        let tabs = ui
            .tabs(
                &field,
                choices.map(|(id, title)| (id, title, ui.heading(title))),
            )
            .unwrap();
        ui.column([
            ui.segmented(&choices)
                .bind(&field)
                .on_change(move |_, id| log.borrow_mut().push(id))
                .build(),
            ui.list(&choices).bind(&field).build(),
            tabs,
        ])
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
        let field = ui.state(10_u64);
        assert!(source.set(field.clone()).is_ok());
        ui.tabs(
            &field,
            [(10, "A", ui.heading("A")), (20, "B", ui.heading("B"))],
        )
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

#[test]
fn conditional_and_keyed_components_release_scopes_and_coalesce_dirty_descendants() {
    use std::{
        cell::{OnceCell, RefCell},
        rc::Rc,
    };
    use zui::app::state::WriteError;
    let state = OnceCell::new();
    let mounts = Rc::new(RefCell::new(Vec::new()));
    let mut host = Desktop::reactive(|ui| {
        let visible = ui.state(true);
        let ids = ui.state(vec![1_u64, 2]);
        assert!(state.set((visible.clone(), ids.clone())).is_ok());
        let mounts = mounts.clone();
        ui.when(&visible, move |ui| {
            let mounts = mounts.clone();
            ui.for_each(
                &ids,
                |id| *id,
                move |ui, id| {
                    let flag = ui.state(false);
                    mounts.borrow_mut().push((*id, flag.clone()));
                    ui.switch().bind(&flag).build().width(98.).height(26.)
                },
            )
            .gap(6.)
        })
        .padding(4.)
    })
    .host()
    .unwrap();
    let (visible, ids) = state.get().unwrap();
    let first = mounts.borrow()[0].1.clone();
    let second = mounts.borrow()[1].1.clone();
    assert_eq!(host.model().pending_refresh().subscriptions, 2);
    first.set(true).unwrap();
    ids.set(vec![2, 1]).unwrap();
    key(&mut host, Key::Tab, true);
    key(&mut host, Key::Tab, false);
    assert_eq!(mounts.borrow().len(), 2);
    assert!(first.get());
    let tree = host.view_context();
    let focus = tree.focused().unwrap();
    assert_eq!(tree.key(focus).unwrap(), Some(&2_u64.into()));
    assert_eq!(tree.layout_box(focus).unwrap().bounds.size.width, 98.);
    ids.set(vec![1]).unwrap();
    key(&mut host, Key::Space, false);
    assert_eq!(second.set(true), Err(WriteError::Disposed));
    assert_eq!(host.model().pending_refresh().subscriptions, 1);
    first.set(false).unwrap();
    visible.set(false).unwrap();
    key(&mut host, Key::Space, false);
    assert_eq!(first.set(true), Err(WriteError::Disposed));
    assert_eq!(host.model().pending_refresh().subscriptions, 0);
    visible.set(true).unwrap();
    key(&mut host, Key::Space, false);
    assert_eq!(mounts.borrow().len(), 3);
    assert_eq!(host.model().pending_refresh().subscriptions, 1);
}

#[test]
fn popup_editors_open_and_dismiss_without_leaking_routes() {
    use zui::widgets::Date;
    let mut host = Desktop::reactive(|ui| {
        let category = ui.state(1_u64);
        let date = Date::new(2027, 1, 1).unwrap();
        ui.column([
            ui.combo_box(&[(1, "One"), (2, "Two")])
                .bind(&category)
                .build(),
            ui.date_picker(date).build(),
        ])
        .gap(4.)
    })
    .font(font())
    .unwrap()
    .size(320., 200.)
    .host()
    .unwrap();
    let count = host.model().pending_refresh().subscriptions;
    for _ in 0..2 {
        toggle_next(&mut host);
        key(&mut host, Key::Space, false);
        let tree = host.view_context();
        assert_eq!(tree.children(tree.root()).unwrap().len(), 2);
        key(&mut host, Key::Escape, true);
        key(&mut host, Key::Escape, false);
        let tree = host.view_context();
        assert_eq!(tree.children(tree.root()).unwrap().len(), 1);
        assert_eq!(host.model().pending_refresh().subscriptions, count);
    }
}

#[test]
fn grid_validates_before_writing_and_edits_the_sorted_business_row() {
    use std::cell::OnceCell;
    use zui::widgets::{TableColumn, TableColumnId, TableRow, TableRowId};
    let rows = OnceCell::new();
    let mut host = Desktop::reactive(|ui| {
        let data = ui.state(vec![
            TableRow::new(TableRowId(7), vec!["B".into(), String::new()]),
            TableRow::new(TableRowId(5), vec!["A".into(), String::new()]),
        ]);
        assert!(rows.set(data.clone()).is_ok());
        ui.table(
            &data,
            [
                TableColumn::new(TableColumnId(1), "Name", 110.),
                TableColumn::new(TableColumnId(2), "Level", 130.),
            ],
        )
        .editable(TableColumnId(2))
        .validate(|_, value| {
            value
                .parse::<u32>()
                .map(|_| ())
                .map_err(|_| "Invalid".into())
        })
        .build()
        .height(180.)
    })
    .font(font())
    .unwrap()
    .size(320., 200.)
    .host()
    .unwrap();
    let rows = rows.get().unwrap();
    // The scroll viewport precedes the first sortable header in tab order.
    key(&mut host, Key::Tab, true);
    key(&mut host, Key::Tab, false);
    toggle_next(&mut host);
    let mut press = |code: Key| {
        key(&mut host, code.clone(), true);
        key(&mut host, code, false);
        host.ime_request().is_some()
    };
    assert!((0..12).any(|_| press(Key::Tab)));
    press(Key::Character("x".into()));
    press(Key::Enter);
    assert!(rows.get().iter().all(|r| r.cells[1].is_empty()));
    press(Key::Backspace);
    press(Key::Character("5".into()));
    press(Key::Enter);
    let values = rows.get();
    assert_eq!(values[0].id, TableRowId(7));
    assert!(values[0].cells[1].is_empty());
    assert_eq!(values[1].cells[1], "5");
}

#[test]
fn a_region_can_move_between_two_dirty_parents_in_either_order() {
    let handles = std::cell::OnceCell::new();
    let mut host = Desktop::reactive(|ui| {
        let left = ui.state(true);
        let flag = ui.state(false);
        assert!(handles.set((left.clone(), flag.clone())).is_ok());
        let control = ui.switch().bind(&flag).build();
        let side = |expected| {
            let left = left.clone();
            let control = control.clone();
            ui.view(move |_| column((left.get() == expected).then(|| control.view())).build())
        };
        ui.row([side(true), side(false)])
    })
    .host()
    .unwrap();
    let (left, flag) = handles.get().unwrap();
    for expected in [false, true, false, true] {
        left.set(expected).unwrap();
        toggle_next(&mut host);
        assert_eq!(flag.get(), !expected);
        assert_eq!(host.model().pending_refresh().subscriptions, 1);
    }
}

#[test]
fn direct_connections_work_without_shared_state_and_stop_feedback() {
    use std::{cell::RefCell, rc::Rc};
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut host = Desktop::reactive(|ui| {
        let a = ui.switch();
        let b = ui.switch();
        let label = ui.label("off");
        let changes = log.clone();
        ui.connect(a.value_changed(), b.set_value());
        ui.connect(b.value_changed().map(|v| !v), a.set_value());
        ui.connect(b.value_changed().map(|v| v.to_string()), label.set_text());
        ui.connect(b.value_changed(), move |_, v| changes.borrow_mut().push(v));
        ui.column([a.build(), b.build(), label.build()])
    })
    .font(font())
    .unwrap()
    .host()
    .unwrap();
    toggle_next(&mut host);
    assert_eq!(*log.borrow(), [true]);
    toggle_next(&mut host);
    assert_eq!(*log.borrow(), [true, false]);
    assert_eq!(host.model().pending_refresh().subscriptions, 2);
}

#[test]
fn dropped_control_slots_are_inert_and_changes_coalesce() {
    use std::{cell::RefCell, rc::Rc};
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut host = Desktop::reactive(|ui| {
        let value = ui.state(false);
        let button = ui.button("Apply");
        let stale = ui.switch().bind(&value);
        let changes = log.clone();
        let live = ui
            .switch()
            .bind(&value)
            .on_change(move |_, v| changes.borrow_mut().push(v));
        let button = button.on_click(move |_| {
            value.set(true).unwrap();
            value.set(false).unwrap();
            value.set(true).unwrap();
        });
        ui.connect(button.clicked(), stale.set_to(false));
        drop(stale.build());
        ui.column([button.build(), live.build()])
    })
    .font(font())
    .unwrap()
    .host()
    .unwrap();
    toggle_next(&mut host);
    assert_eq!(*log.borrow(), [true]);
    key(&mut host, Key::Space, true);
    key(&mut host, Key::Space, false);
    assert_eq!(*log.borrow(), [true]);
}
