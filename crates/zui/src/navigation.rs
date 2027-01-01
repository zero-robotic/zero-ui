//! Window-local navigation. A stack entry owns its route and return channel.
//! Only the visible entry contributes a view to the retained widget tree.
use crate::{
    api::view::View,
    app::{
        reactive::{Component, Events, Region, Tasks},
        state::{Property, Scope},
    },
    render::RenderLimits,
    theme::Theme,
    ui::ReactiveUi,
    widgets::column,
};
use std::{cell::Cell, ops::Deref, rc::Rc};

/// Implement on an enum whose variants carry the parameters of each page.
/// Use an enum for Output if the application returns several kinds of result.
pub trait Route: Sized + 'static {
    type State: 'static;
    type Output: 'static;

    fn build(&self, ui: &mut PageUi<'_, Self>) -> Region;
    fn cache(&self) -> PageCache {
        PageCache::KeepAlive
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageCache {
    /// Retain the page's properties and regions until popped or replaced.
    KeepAlive,
    /// Retain just the route and return channel. Rebuild on return.
    Dispose,
}

/// Visibility here means the active route, independent of window occlusion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageEvent {
    Created,
    Shown,
    Hidden,
    Disposed,
}

type Lifecycle = Box<dyn FnMut(PageEvent)>;

/// Page-local controls, scope and services injected by the window.
pub struct PageUi<'a, R: Route> {
    ui: ReactiveUi<'a, Router<R>>,
    state: &'a R::State,
    scope: &'a Scope,
    tasks: &'a Tasks<Router<R>>,
    lifecycle: Option<Lifecycle>,
}

impl<'a, R: Route> Deref for PageUi<'a, R> {
    type Target = ReactiveUi<'a, Router<R>>;
    fn deref(&self) -> &Self::Target {
        &self.ui
    }
}

impl<R: Route> PageUi<'_, R> {
    pub fn state(&self) -> &R::State {
        self.state
    }
    pub fn scope(&self) -> &Scope {
        self.scope
    }
    pub fn property<T>(&self, value: T) -> Property<T> {
        self.scope.property(value)
    }
    pub fn tasks(&self) -> &Tasks<Router<R>> {
        self.tasks
    }
    /// Set the page's lifecycle handler during construction.
    pub fn on_lifecycle(&mut self, handler: impl FnMut(PageEvent) + 'static) {
        self.lifecycle = Some(Box::new(handler));
    }
    pub fn link(&self, label: impl Into<String>, route: R) -> Region
    where
        R: Clone,
    {
        self.button(label, move |router| router.push(route.clone()))
    }
}

struct Live<R: Route> {
    root: Region,
    visible: Rc<Cell<bool>>,
    lifecycle: Option<Lifecycle>,
    _scope: Scope,
    _tasks: Tasks<Router<R>>,
}

impl<R: Route> Live<R> {
    fn notify(&mut self, event: PageEvent) {
        if let Some(handler) = &mut self.lifecycle {
            handler(event);
        }
    }
    fn hide(&mut self) {
        if self.visible.replace(false) {
            self.notify(PageEvent::Hidden);
        }
    }
}

impl<R: Route> Drop for Live<R> {
    fn drop(&mut self) {
        self.hide();
        self.notify(PageEvent::Disposed);
    }
}

type Reply<R> = Box<dyn FnOnce(&<R as Route>::State, Option<<R as Route>::Output>)>;
struct Entry<R: Route> {
    route: R,
    live: Option<Live<R>>,
    reply: Option<Reply<R>>,
}

/// The model passed to page button and submitted-text handlers.
pub struct Router<R: Route> {
    stack: Vec<Entry<R>>,
    state: R::State,
    revision: Property<u64>,
    events: Events<Self>,
    tasks: Tasks<Self>,
    theme: Theme,
    families: Rc<[String]>,
    limits: RenderLimits,
}

impl<R: Route> Router<R> {
    pub(crate) fn new(
        initial: R,
        state: R::State,
        scope: &Scope,
        events: &Events<Self>,
        tasks: Tasks<Self>,
        style: (Theme, Vec<String>, RenderLimits),
    ) -> Self {
        let (theme, families, limits) = style;
        let mut router = Self {
            stack: Vec::new(),
            state,
            revision: scope.property(0),
            events: events.clone(),
            tasks,
            theme,
            families: families.into(),
            limits,
        };
        router.enter(initial, None);
        router
    }

    pub fn state(&self) -> &R::State {
        &self.state
    }
    pub fn current(&self) -> &R {
        &self.stack.last().expect("root route").route
    }
    pub fn depth(&self) -> usize {
        self.stack.len()
    }
    pub fn can_go_back(&self) -> bool {
        self.depth() > 1
    }

    pub fn push(&mut self, route: R) {
        self.enter(route, None);
    }

    /// Deliver Some(value) on finish, or None on back. The callback runs once,
    /// before the caller is shown or rebuilt, with access to shared state.
    pub fn open(&mut self, route: R, reply: impl FnOnce(&R::State, Option<R::Output>) + 'static) {
        self.enter(route, Some(Box::new(reply)));
    }

    fn enter(&mut self, route: R, reply: Option<Reply<R>>) {
        if let Some(parent) = self.stack.last_mut() {
            let live = parent.live.as_mut().expect("active page");
            live.hide();
            if parent.route.cache() == PageCache::Dispose {
                parent.live = None;
            }
        }
        self.stack.push(Entry {
            route,
            live: None,
            reply,
        });
        self.show();
    }

    /// Continue the same return channel with another route.
    pub fn replace(&mut self, route: R) {
        let top = self.stack.last_mut().expect("root route");
        top.live = None;
        top.route = route;
        self.show();
    }

    /// Discard the entire history and its pending callers, e.g. on sign-out.
    pub fn reset(&mut self, route: R) {
        while self.stack.pop().is_some() {}
        self.enter(route, None);
    }

    /// Back and finish leave a root page in place.
    pub fn back(&mut self) {
        self.pop(None);
    }
    pub fn finish(&mut self, value: R::Output) {
        self.pop(Some(value));
    }

    fn pop(&mut self, result: Option<R::Output>) {
        if !self.can_go_back() {
            return;
        }
        let entry = self.stack.pop().expect("child route");
        drop(entry.live);
        if let Some(reply) = entry.reply {
            reply(&self.state, result);
        }
        self.show();
    }

    fn show(&mut self) {
        let top = self.stack.last_mut().expect("root route");
        let live = top.live.get_or_insert_with(|| {
            let scope = Scope::new();
            let visible = Rc::new(Cell::new(false));
            let active = visible.clone();
            let events = self.events.scoped(&scope).when_active(move || active.get());
            let tasks = self.tasks.scoped(&scope);
            let theme = self.theme.clone();
            let mut ui = PageUi {
                ui: ReactiveUi::new(&events, self.families.to_vec())
                    .with_theme(move || theme.clone()),
                state: &self.state,
                scope: &scope,
                tasks: &tasks,
                lifecycle: None,
            };
            let root = top.route.build(&mut ui);
            let mut live = Live {
                root,
                visible,
                lifecycle: ui.lifecycle,
                _scope: scope,
                _tasks: tasks,
            };
            live.notify(PageEvent::Created);
            live
        });
        live.visible.set(true);
        live.notify(PageEvent::Shown);
        self.revision
            .set(self.revision.get().wrapping_add(1))
            .expect("live window scope");
    }
}

impl<R: Route> Component for Router<R> {
    fn view(&self) -> View {
        let page = self
            .stack
            .last()
            .and_then(|entry| entry.live.as_ref())
            .expect("active page");
        // Different visits, including identical routes, must not inherit focus or drafts.
        column([page.root.view()])
            .keyed(self.revision.get())
            .build()
    }
    fn render_limits(&self) -> RenderLimits {
        self.limits
    }
}

impl<R: Route> Drop for Router<R> {
    fn drop(&mut self) {
        while self.stack.pop().is_some() {}
    }
}
