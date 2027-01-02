use super::*;
use std::sync::Arc;
use zui::types::NodeId;
use zui::widgets::{CheckState, RadioOptionId};
use zui_desktop::app::WidgetHost;
fn find(tree: &zui_core::tree::Tree, key: &str) -> NodeId {
    let mut pending = vec![tree.root()];
    while let Some(id) = pending.pop() {
        if tree.key(id).unwrap() == Some(&zui::api::view::Key::from(key)) {
            return id;
        }
        pending.extend_from_slice(tree.children(id).unwrap());
    }
    panic!("missing {key}");
}

mod gallery {
    use super::*;
    use zui::api::action::WidgetAction;
    use zui::widgets::*;
    #[test]
    fn all_gallery_states_layout_and_actions_round_trip() {
        let mut text = zui_desktop::text::ParleyText::default();
        let families = text
            .register_font(Arc::from(
                include_bytes!("../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
            ))
            .unwrap();
        let mut model = Demo::new(families, None, Page::Basic);
        let mut tree = zui_core::tree::Tree::from_view(model.view(), Default::default()).unwrap();
        let actions = [
            WidgetAction::new(ActionId(100), SelectEvent::Open),
            WidgetAction::new(ActionId(100), SelectEvent::Selected(ListItemId(75))),
            WidgetAction::new(ActionId(104), DialogResult::Accept),
            WidgetAction::new(ActionId(102), MenuEvent::Open(MenuId(0))),
            WidgetAction::new(ActionId(102), MenuEvent::OpenPath(vec![MenuId(3)])),
            WidgetAction::new(
                ActionId(105),
                PopupDismissed {
                    reason: DismissReason::Escape,
                },
            ),
            WidgetAction::new(ActionId(102), MenuEvent::Selected(MenuId(1))),
        ];
        let mut messages: Vec<_> = actions
            .into_iter()
            .map(|action| {
                model.reactive.component().page.set(Page::Overlays).unwrap();
                model
                    .map_action(&ActionEvent {
                        source: tree.root(),
                        action,
                    })
                    .expect("public action maps to app message")
            })
            .collect();
        use composition::Message as Composition;
        messages.extend([
            Message::Catalog(forms::Message::Save),
            Message::Catalog(forms::Message::Notify),
            Message::Catalog(forms::Message::Dismiss),
            Message::Overlays(overlays::Message::Number(35.0)),
            Message::Overlays(overlays::Message::Dialog),
            Message::Basic(basic::Message::Level(75.0)),
            Message::Basic(basic::Message::Level(80.0)),
            Message::Basic(basic::Message::Input("同步内容".into())),
            Message::Extra(Composition::Expand(false)),
            Message::Extra(Composition::Expand(true)),
            Message::Extra(Composition::Expand(false)),
            Message::Extra(Composition::Select(2)),
            Message::Extra(Composition::Select(3)),
            Message::Extra(Composition::Select(1)),
            Message::Extra(Composition::Accordion(AccordionExpansion::Single(Some(
                AccordionId(2),
            )))),
            Message::ToggleTheme,
        ]);
        for message in messages {
            assert!(model.message(message).rebuild);
            for page in Page::ALL {
                model.reactive.component().page.set(page).unwrap();
                tree.reconcile(model.view()).unwrap();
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
        }
        assert_eq!(model.basic.level, 80.0);
        assert_eq!(model.basic.input, "同步内容");
        assert!(model.light);
    }
}

mod overlay_host_tests {
    use super::*;
    use zui::app::Application;
    use zui::platform::{KeyInput, Modifiers, PointerButton};
    #[test]
    fn pointer_and_keyboard_drive_select_dialog_number_and_submenu_round_trips() {
        let mut text = zui_desktop::text::ParleyText::default();
        let families = text
            .register_font(Arc::from(
                include_bytes!("../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
            ))
            .unwrap();
        let mut host = WidgetHost::new(
            Demo::new(families, None, Page::Overlays),
            zui_desktop::layout::TaffyLayout::default(),
            text,
            Default::default(),
        )
        .unwrap();
        let metrics = WindowMetrics {
            extent: zui::types::Extent::new(1100, 800),
            scale: 1.0,
            occluded: false,
        };
        let mut scene = zui::paint::Scene::new();
        host.draw(&mut scene, metrics, Duration::ZERO).unwrap();
        let send = |host: &mut WidgetHost<
            Demo,
            zui_desktop::layout::TaffyLayout,
            zui_desktop::text::ParleyText,
        >,
                    input| {
            host.update(WindowEvent::Input(input), metrics, Duration::ZERO)
                .unwrap();
            host.draw(&mut zui::paint::Scene::new(), metrics, Duration::ZERO)
                .unwrap();
        };
        let click = |host: &mut WidgetHost<
            Demo,
            zui_desktop::layout::TaffyLayout,
            zui_desktop::text::ParleyText,
        >,
                     target: &str| {
            let bounds = host
                .tree()
                .presented_bounds(find(host.tree(), target))
                .unwrap();
            let (x, y) = (bounds.origin.x + 8.0, bounds.origin.y + 8.0);
            let point = zui::types::Point::new(x, y);
            send(host, InputEvent::PointerMoved(point));
            for pressed in [true, false] {
                send(
                    host,
                    InputEvent::PointerButton {
                        button: PointerButton::Primary,
                        pressed,
                        position: Some(point),
                    },
                );
            }
        };
        let key = |key, text, modifiers| {
            InputEvent::Key(KeyInput {
                key,
                text,
                modifiers,
                pressed: true,
                repeat: false,
            })
        };
        click(&mut host, "preset-select");
        let popup_focus = host.tree().focused();
        send(&mut host, key(Key::ArrowDown, None, Modifiers::default()));
        assert_eq!(host.model().overlays.level, 50.0);
        send(&mut host, key(Key::Enter, None, Modifiers::default()));
        assert_eq!(host.model().overlays.level, 75.0);
        assert_ne!(host.tree().focused(), popup_focus);
        click(&mut host, "dialog-trigger");
        send(&mut host, key(Key::Enter, None, Modifiers::default()));
        assert_eq!(host.model().overlays.level, 50.0);
        click(&mut host, "number-input");
        send(
            &mut host,
            key(
                Key::Character("a".into()),
                None,
                Modifiers {
                    control: true,
                    ..Default::default()
                },
            ),
        );
        send(
            &mut host,
            key(
                Key::Character("60".into()),
                Some("60".into()),
                Modifiers::default(),
            ),
        );
        assert_eq!(host.model().overlays.level, 50.0);
        send(&mut host, key(Key::Enter, None, Modifiers::default()));
        assert_eq!(host.model().overlays.level, 60.0);
        click(&mut host, "menu-trigger");
        send(&mut host, key(Key::End, None, Modifiers::default()));
        send(&mut host, key(Key::ArrowRight, None, Modifiers::default()));
        send(&mut host, key(Key::Enter, None, Modifiers::default()));
        assert_eq!(host.model().overlays.level, 100.0);
        click(&mut host, "dialog-trigger");
        let shortcut = || {
            key(
                Key::Character("R".into()),
                None,
                Modifiers {
                    control: true,
                    shift: true,
                    ..Default::default()
                },
            )
        };
        send(&mut host, shortcut());
        assert_eq!(
            host.model().overlays.level,
            100.0,
            "modal blocks background shortcuts"
        );
        send(&mut host, key(Key::Escape, None, Modifiers::default()));
        send(&mut host, shortcut());
        assert_eq!(host.model().overlays.level, 25.0);
    }
}

mod anchor_tests {
    use super::*;
    use zui::app::Application;
    use zui::types::Point;
    #[test]
    fn date_popup_uses_the_activated_start_or_end_button_bounds() {
        use zui::api::action::WidgetAction;
        use zui::widgets::{Date, DateEvent, DatePickerView};
        let mut text = zui_desktop::text::ParleyText::default();
        let families = text
            .register_font(Arc::from(
                include_bytes!("../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
            ))
            .unwrap();
        for action in [302, 303] {
            let mut demo = Demo::new(families.clone(), None, Page::Basic);
            let theme = demo.theme();
            let trigger = DatePickerView::themed(
                &theme,
                Date::new(2026, 11, 1).unwrap(),
                families.clone(),
                ActionId(action),
            )
            .build()
            .unwrap()
            .keyed("date-trigger");
            let view = column([trigger])
                .style(|s| {
                    s.padding = Edges::all(40.0);
                    s.width = Dimension::Length(240.0);
                })
                .build();
            let mut tree = zui_core::tree::Tree::from_view(view, Default::default()).unwrap();
            tree.layout_with_text(
                &mut zui_desktop::layout::TaffyLayout::default(),
                &mut text,
                Size::new(800.0, 800.0),
            )
            .unwrap();
            let source = find(&tree, "date-trigger");
            let button = tree.presented_bounds(source).unwrap();
            let message = demo
                .map_action_with_tree(
                    &ActionEvent {
                        source,
                        action: WidgetAction::new(ActionId(action), DateEvent::Open),
                    },
                    &zui_desktop::app::view_context(&tree),
                )
                .unwrap();
            demo.message(message);
            let overlay = demo.forms.overlay(&theme, &families).unwrap();
            let mut popup = zui_core::tree::Tree::from_view(overlay, Default::default()).unwrap();
            popup
                .layout_with_text(
                    &mut zui_desktop::layout::TaffyLayout::default(),
                    &mut text,
                    Size::new(800.0, 800.0),
                )
                .unwrap();
            let bounds = popup
                .presented_bounds(popup.children(popup.root()).unwrap()[0])
                .unwrap();
            assert!((bounds.origin.x - button.origin.x).abs() < 0.01);
            assert!((bounds.origin.y - button.origin.y - button.size.height).abs() < 0.01);
            demo.forms.apply(forms::Message::CloseDate);
            assert!(demo.forms.overlay(&theme, &families).is_none());
        }
    }
    #[test]
    fn dropdowns_anchor_to_actual_buttons_after_layout_and_scroll() {
        for (width, scale) in [(1100, 1.0), (1280, 2.0)] {
            let mut text = zui_desktop::text::ParleyText::default();
            let families = text
                .register_font(Arc::from(
                    include_bytes!("../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
                ))
                .unwrap();
            let mut host = WidgetHost::new(
                Demo::new(families, None, Page::Basic),
                zui_desktop::layout::TaffyLayout::default(),
                text,
                Default::default(),
            )
            .unwrap();
            let metrics = WindowMetrics {
                extent: zui::types::Extent::new(width, (480.0 * scale) as u32),
                scale,
                occluded: false,
            };
            let mut scene = zui::paint::Scene::new();
            host.draw(&mut scene, metrics, Duration::ZERO).unwrap();
            for (button_key, overlay_key) in [
                ("preset-select", "popup"),
                ("device-combo", "interactions-overlay"),
            ] {
                let nav = if button_key == "preset-select" {
                    "nav-overlays"
                } else {
                    "nav-interactions"
                };
                let bounds = host
                    .tree()
                    .presented_bounds(find(host.tree(), nav))
                    .unwrap();
                let point = Point::new(bounds.origin.x + 8.0, bounds.origin.y + 8.0);
                for pressed in [true, false] {
                    host.update(
                        WindowEvent::Input(InputEvent::PointerButton {
                            button: zui::platform::PointerButton::Primary,
                            pressed,
                            position: Some(point),
                        }),
                        metrics,
                        Duration::ZERO,
                    )
                    .unwrap();
                }
                host.draw(&mut scene, metrics, Duration::ZERO).unwrap();
                let id = find(host.tree(), button_key);
                if button_key == "device-combo" {
                    let before = host.tree().presented_bounds(id).unwrap();
                    host.update(
                        WindowEvent::Input(InputEvent::PointerMoved(Point::new(
                            before.origin.x + 5.0,
                            before.origin.y + 5.0,
                        ))),
                        metrics,
                        Duration::ZERO,
                    )
                    .unwrap();
                    host.update(
                        WindowEvent::Input(InputEvent::Scroll(
                            zui::platform::ScrollDelta::Pixels { x: 0.0, y: -10.0 },
                        )),
                        metrics,
                        Duration::ZERO,
                    )
                    .unwrap();
                    host.draw(&mut scene, metrics, Duration::ZERO).unwrap();
                    assert!(host.tree().presented_bounds(id).unwrap().origin.y < before.origin.y);
                }
                let button = host.tree().presented_bounds(id).unwrap();
                let point = Point::new(button.origin.x + 5.0, button.origin.y + 5.0);
                for pressed in [true, false] {
                    host.update(
                        WindowEvent::Input(InputEvent::PointerButton {
                            button: zui::platform::PointerButton::Primary,
                            pressed,
                            position: Some(point),
                        }),
                        metrics,
                        Duration::ZERO,
                    )
                    .unwrap();
                }
                host.draw(&mut scene, metrics, Duration::ZERO).unwrap();
                let overlay = find(host.tree(), overlay_key);
                let content = host.tree().children(overlay).unwrap()[0];
                let popup = host.tree().presented_bounds(content).unwrap();
                assert!(
                    (popup.origin.x - button.origin.x).abs() < 0.01,
                    "{button_key}: {button:?} vs {popup:?}"
                );
                assert!(
                    (popup.origin.y - button.origin.y - button.size.height).abs() < 0.01,
                    "{button_key}: {button:?} vs {popup:?}"
                );
                assert!((popup.size.width - button.size.width).abs() < 0.01);
                let action = host
                    .update(WindowEvent::Resized, metrics, Duration::ZERO)
                    .unwrap();
                assert!(action.redraw);
                host.draw(&mut scene, metrics, Duration::ZERO).unwrap();
                assert!(!host.tree().contains(overlay));
            }
        }
    }
}

#[test]
fn navigation_preserves_page_values_and_closes_popups() {
    let mut demo = Demo::new(Vec::new(), None, Page::Basic);
    demo.message(Message::Basic(basic::Message::Level(80.0)));
    demo.message(Message::Basic(basic::Message::Input("保留内容".into())));
    demo.message(Message::Navigate(Page::Overlays));
    demo.message(Message::Overlays(overlays::Message::Number(25.0)));
    demo.message(Message::Overlays(overlays::Message::Dialog));
    assert!(demo.overlays.overlay(&demo.theme(), &[]).is_some());
    for page in Page::ALL {
        demo.message(Message::Navigate(page));
        assert_eq!(demo.page(), page);
        assert!(demo.overlays.overlay(&demo.theme(), &[]).is_none());
        let tree = zui_core::tree::Tree::from_view(demo.view(), Default::default()).unwrap();
        find(&tree, &format!("page-{}", page.key()));
    }
    demo.message(Message::Navigate(Page::Basic));
    demo.message(Message::ToggleTheme);
    assert_eq!(demo.basic.level, 80.0);
    assert_eq!(demo.basic.input, "保留内容");
    assert_eq!(demo.overlays.level, 25.0);
    assert!(demo.light);
}

#[test]
fn embedded_bindings_keep_local_refresh_and_finish_tasks_when_hidden() {
    use zui::platform::KeyInput;
    let mut text = zui_desktop::text::ParleyText::default();
    let families = text
        .register_font(Arc::from(
            include_bytes!("../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let mut layout = zui_desktop::layout::TaffyLayout::default();
    let size = Size::new(1100.0, 800.0);
    let mut demo = Demo::new(families, None, Page::Basic);
    demo.message(Message::Navigate(Page::Bindings));
    let mut tree = zui_core::tree::Tree::from_view(demo.view(), Default::default()).unwrap();
    demo.view_committed();
    tree.layout_with_text(&mut layout, &mut text, size).unwrap();
    let key = |key, pressed| {
        InputEvent::Key(KeyInput {
            key,
            pressed,
            repeat: false,
            text: None,
            modifiers: Default::default(),
        })
    };
    tree.request_focus(Some(find(&tree, "binding-size")))
        .unwrap();
    let action = tree
        .dispatch_input(key(Key::ArrowRight, true))
        .unwrap()
        .actions
        .pop()
        .unwrap();
    let response = demo.action(&action, &zui_desktop::app::view_context(&tree));
    assert!(!response.rebuild);
    assert!(demo.view_is_dirty());
    assert_eq!(demo.reactive.component().values().0, 19.0);
    assert_eq!(
        demo.basic.level, 50.0,
        "binding action must not update another page"
    );
    let ViewUpdate::Subtrees(updates) = demo.view_update(&zui_desktop::app::view_context(&tree))
    else {
        panic!("a field edit should refresh only dependent controls");
    };
    assert_eq!(
        updates.len(),
        4,
        "slider, number input, preview and save button"
    );
    tree.reconcile_subtrees(updates).unwrap();
    demo.view_committed();
    tree.layout_with_text(&mut layout, &mut text, size).unwrap();
    tree.request_focus(Some(find(&tree, "binding-save")))
        .unwrap();
    tree.dispatch_input(key(Key::Space, true)).unwrap();
    let action = tree
        .dispatch_input(key(Key::Space, false))
        .unwrap()
        .actions
        .pop()
        .unwrap();
    demo.action(&action, &zui_desktop::app::view_context(&tree));
    assert!(demo.reactive.component().values().2);
    demo.message(Message::Navigate(Page::Basic));
    let metrics = WindowMetrics {
        extent: zui::types::Extent::new(1100, 800),
        scale: 1.0,
        occluded: false,
    };
    let started = std::time::Instant::now();
    while demo.reactive.component().values().2 {
        assert!(started.elapsed() < Duration::from_secs(2));
        demo.update(WindowEvent::ExternalWake, metrics, Duration::ZERO);
        std::thread::yield_now();
    }
    assert_eq!(demo.reactive.component().values(), (19.0, 19.0, false));
    assert!(!demo.view_is_dirty());
    demo.message(Message::Navigate(Page::Bindings));
    let tree = zui_core::tree::Tree::from_view(demo.view(), Default::default()).unwrap();
    demo.message(Message::ToggleTheme);
    assert!(demo.light);
    assert!(demo.reactive.component().light.get());
    assert!(
        matches!(
            demo.view_update(&zui_desktop::app::view_context(&tree)),
            ViewUpdate::Root(_)
        ),
        "theme update must retain the gallery shell"
    );
}

mod basic_controls {
    use super::*;
    use zui::app::Application;
    use zui::platform::KeyInput;
    #[test]
    fn controlled_actions_round_trip_through_demo_model_and_tab_order() {
        let mut text = zui_desktop::text::ParleyText::default();
        let families = text
            .register_font(Arc::from(
                include_bytes!("../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
            ))
            .unwrap();
        let model = Demo::new(families, None, Page::Basic);
        let mut host = WidgetHost::new(
            model,
            zui_desktop::layout::TaffyLayout::default(),
            text,
            Default::default(),
        )
        .unwrap();
        let metrics = WindowMetrics {
            extent: zui::types::Extent::new(1100, 800),
            scale: 1.0,
            occluded: false,
        };
        let send = |host: &mut WidgetHost<
            Demo,
            zui_desktop::layout::TaffyLayout,
            zui_desktop::text::ParleyText,
        >,
                    key| {
            host.update(
                WindowEvent::Input(InputEvent::Key(KeyInput {
                    key,
                    pressed: true,
                    repeat: false,
                    text: None,
                    modifiers: Default::default(),
                })),
                metrics,
                Duration::ZERO,
            )
            .unwrap()
        };
        send(&mut host, Key::Tab);
        let button = host.tree().focused().unwrap();
        for _ in 0..20 {
            send(&mut host, Key::Tab);
            if host.tree().focused() == Some(find(host.tree(), "show-details")) {
                break;
            }
        }
        let checkbox = host.tree().focused().unwrap();
        assert_eq!(checkbox, find(host.tree(), "show-details"));
        send(&mut host, Key::Tab);
        let radio = host.tree().focused().unwrap();
        assert_ne!(button, checkbox);
        assert_ne!(radio, checkbox);
        assert!(send(&mut host, Key::ArrowDown).redraw);
        assert_eq!(host.model().basic.mode, RadioOptionId(2));
        host.draw(&mut zui::paint::Scene::new(), metrics, Duration::ZERO)
            .unwrap();
        assert_eq!(host.tree().focused(), Some(radio));
        send(&mut host, Key::ArrowUp);
        assert_eq!(host.model().basic.mode, RadioOptionId(1));
        send(&mut host, Key::Tab);
        let slider = host.tree().focused().unwrap();
        assert_ne!(slider, radio);
        assert!(send(&mut host, Key::End).redraw);
        assert_eq!(host.model().basic.level, 100.0);
        send(&mut host, Key::Home);
        assert_eq!(host.model().basic.level, 0.0);
        send(&mut host, Key::Tab);
        let first_step = host.tree().focused().unwrap();
        assert_eq!(
            host.tree().key(first_step).unwrap(),
            Some(&"increment".into())
        );
        send(&mut host, Key::Enter);
        assert_eq!(host.model().basic.level, 5.0);
        host.draw(&mut zui::paint::Scene::new(), metrics, Duration::ZERO)
            .unwrap();
        let bounds = host.tree().presented_bounds(slider).unwrap();
        let origin = bounds.origin;
        let start = origin.x + 18.0;
        let length = bounds.size.width - 36.0;
        let point = |fraction| {
            zui::types::Point::new(
                start + length * fraction,
                origin.y + bounds.size.height / 2.0,
            )
        };
        host.update(
            WindowEvent::Input(InputEvent::PointerButton {
                button: zui::platform::PointerButton::Primary,
                pressed: true,
                position: Some(point(0.0)),
            }),
            metrics,
            Duration::ZERO,
        )
        .unwrap();
        for (fraction, value) in [(0.7, 70.0), (0.9, 90.0)] {
            host.update(
                WindowEvent::Input(InputEvent::PointerMoved(point(fraction))),
                metrics,
                Duration::ZERO,
            )
            .unwrap();
            assert_eq!(host.model().basic.level, value);
            assert_eq!(host.tree().pointer_capture(), Some(slider));
        }
        host.update(
            WindowEvent::Input(InputEvent::PointerButton {
                button: zui::platform::PointerButton::Primary,
                pressed: false,
                position: Some(point(0.9)),
            }),
            metrics,
            Duration::ZERO,
        )
        .unwrap();
        assert!(host.tree().pointer_capture().is_none());
        send(&mut host, Key::Tab);
        let decrement = host.tree().focused().unwrap();
        assert_ne!(decrement, slider);
        assert!(send(&mut host, Key::Enter).redraw);
        assert_eq!(host.model().basic.level, 85.0);
        assert_eq!(host.tree().focused(), Some(decrement));
        send(&mut host, Key::Tab);
        let increment = host.tree().focused().unwrap();
        assert_ne!(increment, decrement);
        assert!(send(&mut host, Key::Enter).redraw);
        assert_eq!(host.model().basic.level, 90.0);
        assert_eq!(host.tree().focused(), Some(increment));
        host.draw(&mut zui::paint::Scene::new(), metrics, Duration::ZERO)
            .unwrap();
        send(&mut host, Key::Tab);
        let input = host.tree().focused().unwrap();
        assert_ne!(input, slider);
        host.update(
            WindowEvent::Input(InputEvent::Key(KeyInput {
                key: Key::Character("x".into()),
                text: Some("x".into()),
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            })),
            metrics,
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!(host.model().basic.input, "ZUI 中文输入x");
        host.draw(&mut zui::paint::Scene::new(), metrics, Duration::ZERO)
            .unwrap();
        assert_eq!(host.tree().focused(), Some(input));
        send(&mut host, Key::Backspace);
        assert_eq!(host.model().basic.input, "ZUI 中文输入");
        for _ in 0..20 {
            send(&mut host, Key::Tab);
            if host.tree().focused() == Some(button) {
                break;
            }
        }
        assert_eq!(host.tree().focused(), Some(button));
        assert_eq!(host.model().basic.details, CheckState::Checked);
        assert!(!host.model().light);
        send(&mut host, Key::Enter);
        assert!(host.model().light);
        assert!(host.tree().contains(increment));
        assert!(host.tree().contains(decrement));
        assert_eq!(host.model().basic.level, 90.0);

        use zui::platform::PointerButton;
        for page in [Page::Composition, Page::Basic] {
            host.draw(&mut zui::paint::Scene::new(), metrics, Duration::ZERO)
                .unwrap();
            let node = find(host.tree(), &format!("nav-{}", page.key()));
            let bounds = host.tree().presented_bounds(node).unwrap();
            for pressed in [true, false] {
                host.update(
                    WindowEvent::Input(InputEvent::PointerButton {
                        button: PointerButton::Primary,
                        pressed,
                        position: Some(zui::types::Point::new(
                            bounds.origin.x + 8.0,
                            bounds.origin.y + 8.0,
                        )),
                    }),
                    metrics,
                    Duration::ZERO,
                )
                .unwrap();
            }
            assert_eq!(host.model().page(), page);
        }
        assert_eq!(host.model().basic.level, 90.0);
    }
}

#[test]
fn smoke_deadline_remains_active_when_monitoring_is_paused() {
    let mut model = Demo::new(Vec::new(), Some(Duration::from_secs(1)), Page::Basic);
    model.message(Message::Navigate(Page::Dashboard));
    let metrics = WindowMetrics {
        extent: zui::types::Extent::new(800, 480),
        scale: 1.0,
        occluded: false,
    };
    model.update(WindowEvent::Resumed, metrics, Duration::ZERO);
    let response = model.message(Message::Dashboard(dashboard::Message::Running(false)));
    assert!(
        response
            .window
            .wake_at
            .is_some_and(|deadline| deadline <= Duration::from_secs(1))
    );
    assert!(
        model
            .update(WindowEvent::Wake, metrics, Duration::from_secs(1))
            .window
            .exit
    );
}
