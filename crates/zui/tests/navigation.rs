#![cfg(feature = "desktop")]
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};
use zui::{
    app::{
        Application, ViewAction,
        reactive::{PostError, ReactiveApplication, Region, TaskSender},
        state::{Property, WriteError},
    },
    desktop::{Desktop, DesktopHost},
    navigation::{
        PageCache,
        PageEvent::{self, *},
        PageUi, Route, Router,
    },
    platform::{InputEvent, Key, KeyInput, WindowEvent, WindowMetrics},
    types::Extent,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Home,
    Edit(u32),
    Temporary,
}

type Trace = Rc<RefCell<Vec<(Screen, PageEvent)>>>;
struct Shared {
    flag: Property<bool>,
    locals: RefCell<Vec<Property<bool>>>,
    senders: RefCell<Vec<TaskSender<Router<Screen>>>>,
    replies: RefCell<Vec<Option<u32>>>,
    log: Trace,
    labels: Rc<Cell<usize>>,
}

impl Route for Screen {
    type State = Shared;
    type Output = u32;

    fn cache(&self) -> PageCache {
        if *self == Self::Temporary {
            PageCache::Dispose
        } else {
            PageCache::KeepAlive
        }
    }
    fn build(&self, ui: &mut PageUi<'_, Self>) -> Region {
        let route = *self;
        let log = ui.state().log.clone();
        ui.on_lifecycle(move |event| log.borrow_mut().push((route, event)));
        let local = ui.field(false);
        ui.state().locals.borrow_mut().push(local.source().clone());
        ui.state().senders.borrow_mut().push(ui.tasks().sender());
        match route {
            Self::Home | Self::Temporary => {
                let labels = ui.state().labels.clone();
                ui.column(
                    [
                        ui.button("Edit", |nav| {
                            nav.open(Self::Edit(42), |state, reply| {
                                state.replies.borrow_mut().push(reply);
                            })
                        }),
                        local.switch(),
                        ui.bind(&ui.state().flag).display(move |flag| {
                            labels.set(labels.get() + 1);
                            flag.to_string()
                        }),
                    ],
                    4.,
                )
            }
            Self::Edit(id) => ui.column(
                [
                    ui.button("Confirm", move |nav| nav.finish(id)),
                    ui.button("Cancel", Router::back),
                    ui.bind(&ui.state().flag).checkbox("Shared"),
                    ui.link("Another", Self::Edit(id)),
                ],
                4.,
            ),
        }
    }
}
type Model = ReactiveApplication<Router<Screen>>;
fn host(initial: Screen, log: Trace) -> impl DesktopHost<Model> {
    Desktop::pages(initial, move |scope| Shared {
        flag: scope.property(false),
        locals: Default::default(),
        senders: Default::default(),
        replies: Default::default(),
        log,
        labels: Default::default(),
    })
    .font(Arc::from(
        include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
    ))
    .unwrap()
    .host()
    .unwrap()
}
fn metrics() -> WindowMetrics {
    WindowMetrics {
        extent: Extent::new(360, 300),
        scale: 1.,
        occluded: false,
    }
}
fn press(host: &mut impl Application, key: Key) {
    for pressed in [true, false] {
        host.update(
            WindowEvent::Input(InputEvent::Key(KeyInput {
                key: key.clone(),
                pressed,
                repeat: false,
                text: None,
                modifiers: Default::default(),
            })),
            metrics(),
            Duration::ZERO,
        )
        .unwrap();
    }
}
fn activate(host: &mut impl Application, n: usize) {
    for _ in 0..n {
        press(host, Key::Tab);
    }
    press(host, Key::Space);
    host.animate(metrics(), Duration::ZERO).unwrap();
}
fn wake(host: &mut impl Application) {
    host.update(WindowEvent::ExternalWake, metrics(), Duration::ZERO)
        .unwrap();
    host.animate(metrics(), Duration::ZERO).unwrap();
}

#[test]
fn hidden_pages_observe_latest_state_on_return_and_results_are_delivered_once() {
    use Screen::*;
    let trace = Trace::default();
    let mut host = host(Home, trace.clone());
    let local = host.model().component().state().locals.borrow()[0].clone();
    local.set(true).unwrap();
    activate(&mut host, 1);
    assert_eq!(host.model().component().current(), &Edit(42));
    let before = host.model().component().state().labels.get();
    activate(&mut host, 3);
    assert!(host.model().component().state().flag.get());
    assert_eq!(host.model().component().state().labels.get(), before);
    activate(&mut host, 2); // wrap from checkbox through link to confirm
    let nav = host.model().component();
    assert_eq!(nav.current(), &Home);
    assert_eq!(*nav.state().replies.borrow(), [Some(42)]);
    assert!(nav.state().labels.get() > before);
    assert!(local.get());
    assert_eq!(nav.state().locals.borrow().len(), 2);
    assert_eq!(
        nav.state().locals.borrow()[1].set(true),
        Err(WriteError::Disposed)
    );
    assert_eq!(host.model().pending_refresh().subscriptions, 2);
    activate(&mut host, 1);
    activate(&mut host, 2);
    assert_eq!(
        *host.model().component().state().replies.borrow(),
        [Some(42), None]
    );
    drop(host);
    assert_eq!(local.set(false), Err(WriteError::Disposed));
    assert_eq!(
        *trace.borrow(),
        [
            (Home, Created),
            (Home, Shown),
            (Home, Hidden),
            (Edit(42), Created),
            (Edit(42), Shown),
            (Edit(42), Hidden),
            (Edit(42), Disposed),
            (Home, Shown),
            (Home, Hidden),
            (Edit(42), Created),
            (Edit(42), Shown),
            (Edit(42), Hidden),
            (Edit(42), Disposed),
            (Home, Shown),
            (Home, Hidden),
            (Home, Disposed)
        ]
    );
}

#[test]
fn dispose_recreates_page_and_cancels_queued_or_late_task_results() {
    use Screen::*;
    let mut host = host(Temporary, Trace::default());
    let state = host.model().component().state();
    let sender = state.senders.borrow()[0].clone();
    let local = state.locals.borrow()[0].clone();
    local.set(true).unwrap();
    sender
        .post(|nav| {
            nav.open(Edit(7), |s, result| s.replies.borrow_mut().push(result));
            ViewAction::default()
        })
        .unwrap();
    sender.post(|_| panic!("disposed completion ran")).unwrap();
    wake(&mut host);
    assert_eq!(local.set(false), Err(WriteError::Disposed));
    assert_eq!(
        sender.post(|_| ViewAction::default()),
        Err(PostError::Disposed)
    );
    assert_eq!(host.model().pending_refresh().subscriptions, 4);
    activate(&mut host, 1);
    let nav = host.model().component();
    assert_eq!(nav.current(), &Temporary);
    assert!(!nav.state().locals.borrow()[2].get());
    assert_eq!(*nav.state().replies.borrow(), [Some(7)]);
    assert_eq!(host.model().pending_refresh().subscriptions, 2);
}

#[test]
fn repeated_routes_are_isolated_and_replace_preserves_the_return_channel() {
    use Screen::*;
    let mut host = host(Home, Trace::default());
    activate(&mut host, 1);
    activate(&mut host, 4);
    let nav = host.model().component();
    assert_eq!(nav.depth(), 3);
    let locals = nav.state().locals.borrow();
    locals[1].set(true).unwrap();
    assert!(!locals[2].get());
    drop(locals);
    activate(&mut host, 2);
    let sender = host.model().component().state().senders.borrow()[1].clone();
    sender
        .post(|nav| {
            nav.replace(Edit(8));
            ViewAction::default()
        })
        .unwrap();
    wake(&mut host);
    activate(&mut host, 1);
    let nav = host.model().component();
    assert_eq!(*nav.state().replies.borrow(), [Some(8)]);
    assert!(!nav.can_go_back());
    let sender = nav.state().senders.borrow()[0].clone();
    sender
        .post(|nav| {
            nav.back();
            nav.finish(0);
            assert_eq!(nav.depth(), 1);
            nav.open(Edit(3), |_, _| panic!("caller removed by reset"));
            nav.reset(Temporary);
            ViewAction::default()
        })
        .unwrap();
    wake(&mut host);
    assert_eq!(host.model().component().depth(), 1);
    assert_eq!(host.model().component().current(), &Temporary);
    assert_eq!(host.model().pending_refresh().subscriptions, 2);
}
