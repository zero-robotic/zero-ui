//! Independent view observation scopes. Only this upper layer resolves markers
//! to retained nodes; core transports markers as uninterpreted associations.
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
use zui_core::api::view::{View, ViewMarker};
use zui_core::state::Observer;
use zui_core::tree::Tree;
use zui_render::types::NodeId;

thread_local! {
    static MOUNTS: RefCell<Vec<Vec<Weak<RegionInner>>>> = const { RefCell::new(Vec::new()) };
}

/// Optional independently refreshed UI region. Create it once with captured
/// property handles, then place `region.view()` in a component's description.
/// Put root styles/keys inside the builder so partial rebuilds preserve them.
/// One region may be mounted only once in a description. Moving it preserves
/// its external state, but follows ordinary retained Key rules for widget state.
#[derive(Clone)]
pub struct Region(Rc<RegionInner>);
#[derive(Default)]
pub(super) struct Queue(RefCell<Vec<Weak<RegionInner>>>);
impl Queue {
    pub fn pending(&self) -> bool {
        !self.0.borrow().is_empty()
    }
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
    pub fn drain(&self) -> Vec<Rc<RegionInner>> {
        self.0
            .borrow_mut()
            .drain(..)
            .filter_map(|weak| weak.upgrade())
            .filter(|region| {
                if !region.observer.borrow().is_dirty() {
                    return false;
                }
                let mut parent = region.parent.borrow().upgrade();
                while let Some(ancestor) = parent {
                    if ancestor.observer.borrow().is_dirty() {
                        return false;
                    }
                    parent = ancestor.parent.borrow().upgrade();
                }
                true
            })
            .collect()
    }
}

pub(super) struct RegionInner {
    queue: RefCell<Weak<Queue>>,
    parent: RefCell<Weak<RegionInner>>,
    name: Option<String>,
    build: Rc<dyn Fn() -> View>,
    observer: RefCell<Observer>,
    marker: ViewMarker,
    children: RefCell<Vec<Weak<RegionInner>>>,
}
impl Region {
    pub fn new(build: impl Fn() -> View + 'static) -> Self {
        Self::create(None, build)
    }
    fn create(name: Option<String>, build: impl Fn() -> View + 'static) -> Self {
        Self(Rc::new_cyclic(|weak: &Weak<RegionInner>| {
            let owner = weak.clone();
            RegionInner {
                queue: Default::default(),
                parent: Default::default(),
                name,
                build: Rc::new(build),
                observer: RefCell::new(Observer::notifying(move || {
                    if let Some(region) = owner.upgrade()
                        && let Some(queue) = region.queue.borrow().upgrade()
                    {
                        queue.0.borrow_mut().push(owner.clone());
                    }
                })),
                marker: ViewMarker::default(),
                children: RefCell::new(Vec::new()),
            }
        }))
    }
    pub fn named(name: impl Into<String>, build: impl Fn() -> View + 'static) -> Self {
        Self::create(Some(name.into()), build)
    }
    /// Transform the description inside its observation boundary. This adds no
    /// widget or nested marker, so partial refreshes retain all modifiers.
    pub fn map_view(self, edit: impl Fn(View) -> View + 'static) -> Self {
        let build = self.0.build.clone();
        Self::create(self.0.name.clone(), move || edit(build()))
    }
    pub fn view(&self) -> View {
        let view = self.0.render();
        MOUNTS.with_borrow_mut(|stack| {
            if let Some(mounts) = stack.last_mut() {
                mounts.push(Rc::downgrade(&self.0));
            }
        });
        view
    }
}
impl RegionInner {
    fn render(&self) -> View {
        let (mut view, children) = collect(|| {
            self.observer
                .borrow_mut()
                .observe_isolated(|| (self.build)())
        });
        assert!(
            view.marker.is_none(),
            "nested regions need distinct root nodes"
        );
        view.marker = Some(self.marker.clone());
        *self.children.borrow_mut() = children;
        view
    }
}

pub(super) fn collect<T>(build: impl FnOnce() -> T) -> (T, Vec<Weak<RegionInner>>) {
    MOUNTS.with_borrow_mut(|stack| stack.push(Vec::new()));
    struct Pop(bool);
    impl Drop for Pop {
        fn drop(&mut self) {
            if self.0 {
                MOUNTS.with_borrow_mut(|stack| {
                    stack.pop();
                });
            }
        }
    }
    let mut guard = Pop(true);
    let value = build();
    let mounts = MOUNTS.with_borrow_mut(|stack| stack.pop().unwrap());
    guard.0 = false;
    (value, mounts)
}
pub(super) fn detach(mounts: &[Weak<RegionInner>]) {
    for region in mounts.iter().filter_map(Weak::upgrade) {
        region.queue.take();
        region.parent.take();
        detach(&region.children.borrow());
    }
}
pub(super) fn attach(mounts: &[Weak<RegionInner>], queue: &Rc<Queue>, parent: Weak<RegionInner>) {
    for region in mounts.iter().filter_map(Weak::upgrade) {
        assert!(
            region.queue.borrow().upgrade().is_none(),
            "a region cannot be mounted more than once"
        );
        region.parent.replace(parent.clone());
        region.queue.replace(Rc::downgrade(queue));
        if region.observer.borrow().is_dirty() {
            queue.0.borrow_mut().push(Rc::downgrade(&region));
        }
        attach(&region.children.borrow(), queue, Rc::downgrade(&region));
    }
}
impl Drop for RegionInner {
    fn drop(&mut self) {
        if self.queue.get_mut().upgrade().is_some() {
            detach(self.children.get_mut());
        }
    }
}
/// Detach the whole batch first. A child may move between independently
/// invalidated parents in either order without being mounted twice.
pub(super) fn refresh(
    queue: &Rc<Queue>,
    targets: Vec<NodeId>,
    regions: Vec<Rc<RegionInner>>,
) -> Vec<(NodeId, View)> {
    for region in &regions {
        detach(&region.children.borrow());
    }
    targets
        .into_iter()
        .zip(regions)
        .map(|(root, region)| {
            let view = region.render();
            attach(&region.children.borrow(), queue, Rc::downgrade(&region));
            (root, view)
        })
        .collect()
}

pub(super) fn locate(tree: &Tree, regions: &[Rc<RegionInner>]) -> Option<Vec<NodeId>> {
    regions
        .iter()
        .map(|region| tree.node_for_marker(&region.marker))
        .collect()
}

/// Pending property changes for one independently observed region.
#[derive(Clone, Debug)]
pub struct RegionChanges {
    pub name: Option<String>,
    pub properties: Vec<zui_core::state::StateChange>,
}
pub(super) fn changes(mounts: &[Weak<RegionInner>], output: &mut Vec<RegionChanges>) {
    for mount in mounts {
        if let Some(region) = mount.upgrade() {
            let properties = region.observer.borrow().changes();
            if !properties.is_empty() {
                output.push(RegionChanges {
                    name: region.name.clone(),
                    properties,
                });
            }
            changes(&region.children.borrow(), output);
        }
    }
}
