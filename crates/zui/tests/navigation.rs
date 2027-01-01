#![cfg(feature = "desktop")]
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};
use zui::ui::LayoutExt;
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
    StateOnly,
    Editor,
}

type Trace = Rc<RefCell<Vec<(Screen, PageEvent)>>>;
struct Shared {
    flag: Property<bool>,
    text: Property<String>,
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
        } else if *self == Self::StateOnly {
            PageCache::KeepState
        } else {
            PageCache::KeepAlive
        }
    }
    fn build(&self, ui: &mut PageUi<'_, Self>) -> Region {
        let route = *self;
        let log = ui.shared().log.clone();
        ui.on_lifecycle(move |event| log.borrow_mut().push((route, event)));
        let local = ui.state(false);
        ui.shared().locals.borrow_mut().push(local.clone());
        ui.shared().senders.borrow_mut().push(ui.tasks().sender());
        match route {
            Self::Editor => ui.text_input("Name").bind(&ui.shared().text).build(),
            Self::Home | Self::Temporary | Self::StateOnly => {
                let labels = ui.shared().labels.clone();
                ui.column([
                    ui.button("Edit")
                        .on_click(|nav| {
                            nav.open(Self::Edit(42), |state, reply| {
                                state.replies.borrow_mut().push(reply);
                            })
                        })
                        .build(),
                    ui.switch().bind(&local).build(),
                    ui.display(&ui.shared().flag, move |flag| {
                        labels.set(labels.get() + 1);
                        flag.to_string()
                    }),
                ])
                .gap(4.)
            }
            Self::Edit(id) => ui
                .column([
                    ui.button("Confirm")
                        .on_click(move |nav| nav.finish(id))
                        .build(),
                    ui.button("Cancel").on_click(Router::back).build(),
                    ui.checkbox("Shared").bind(&ui.shared().flag).build(),
                    ui.link("Another", Self::Edit(id)),
                ])
                .gap(4.),
        }
    }
}
type Model = ReactiveApplication<Router<Screen>>;
fn host(initial: Screen, log: Trace) -> impl DesktopHost<Model> {
    limited_host(initial, log, 3)
}
fn limited_host(initial: Screen, log: Trace, budget: usize) -> impl DesktopHost<Model> {
    Desktop::pages(initial, move |scope| Shared {
        flag: scope.property(false),
        text: scope.property("abc".to_owned()),
        locals: Default::default(),
        senders: Default::default(),
        replies: Default::default(),
        log,
        labels: Default::default(),
    })
    .page_cache_limit(budget)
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
                text: match &key {
                    Key::Character(s) if pressed => Some(s.clone()),
                    _ => None,
                },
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
    activate(&mut host, 0); // focus returned to the original Edit button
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

#[test]
fn cache_budget_evicts_only_the_oldest_dormant_tree() {
    let mut host = limited_host(Screen::Home, Trace::default(), 1);
    let local = host.model().component().state().locals.borrow()[0].clone();
    local.set(true).unwrap();
    activate(&mut host, 1);
    activate(&mut host, 4);
    activate(&mut host, 2);
    assert!(host.view_context().focused().is_some());
    activate(&mut host, 2); // Another -> Confirm -> Cancel
    assert_eq!(host.model().component().current(), &Screen::Home);
    assert!(host.view_context().focused().is_none());
    assert!(local.get());
    assert_eq!(host.model().component().state().locals.borrow().len(), 3);
}
#[test]
fn state_only_and_zero_tree_budget_retain_fields_but_drop_focus() {
    for (screen, limit) in [(Screen::StateOnly, 3), (Screen::Home, 0)] {
        let mut host = limited_host(screen, Trace::default(), limit);
        let local = host.model().component().state().locals.borrow()[0].clone();
        local.set(true).unwrap();
        activate(&mut host, 1);
        activate(&mut host, 2);
        assert_eq!(host.model().component().current(), &screen);
        assert!(host.view_context().focused().is_none());
        assert!(local.get());
        assert_eq!(host.model().component().state().locals.borrow().len(), 2);
    }
}

#[test]
fn parked_editor_restores_the_caret_with_a_new_native_session() {
    let mut host = host(Screen::Editor, Trace::default());
    press(&mut host, Key::Tab);
    press(&mut host, Key::Home);
    press(&mut host, Key::ArrowRight);
    let old = host.ime_request().unwrap().session;
    let sender = host.model().component().state().senders.borrow()[0].clone();
    sender
        .post(|nav| {
            nav.push(Screen::Edit(1));
            ViewAction::default()
        })
        .unwrap();
    wake(&mut host);
    assert!(host.ime_request().is_none());
    activate(&mut host, 1);
    assert_ne!(host.ime_request().unwrap().session, old);
    press(&mut host, Key::Character("X".into()));
    assert_eq!(host.model().component().state().text.get(), "aXbc");
}

#[test]
fn multiple_pushes_before_commit_cannot_recache_an_evicted_page() {
    let mut host = limited_host(Screen::Home, Trace::default(), 1);
    let sender = host.model().component().state().senders.borrow()[0].clone();
    sender
        .post(|nav| {
            nav.push(Screen::Edit(1));
            nav.push(Screen::Edit(2));
            ViewAction::default()
        })
        .unwrap();
    wake(&mut host);
    assert_eq!(host.model().component().cached_trees(), 0);
    activate(&mut host, 4);
    assert_eq!(host.model().component().cached_trees(), 1);
}
