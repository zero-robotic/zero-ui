//! Single-threaded UI state. Independent of widgets, trees and platform services.
//!
//! Create properties once in a component's scope; observe reads while building
//! its view. Writes mark observers dirty once per observation cycle, so
//! several writes naturally coalesce without dropping operation events.
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
};

thread_local! {
    static READS: RefCell<Vec<Vec<Dependency>>> = const { RefCell::new(Vec::new()) };
    static COMPUTING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct Signal {
    dirty: Cell<bool>,
    enqueue: Option<Box<dyn Fn()>>,
}
impl Signal {
    fn invalidate(&self) {
        if !self.dirty.replace(true)
            && let Some(enqueue) = &self.enqueue
        {
            enqueue();
        }
    }
}

#[derive(Default)]
struct Revision {
    version: Cell<u64>,
    readers: RefCell<BTreeMap<*const Signal, Weak<Signal>>>,
}
impl Revision {
    fn notify(&self) {
        // One-shot subscriptions. A reentrant notification cannot borrow this list.
        let readers = self.readers.take();
        for reader in readers.into_values().filter_map(|r| r.upgrade()) {
            reader.invalidate();
        }
    }
}
impl Drop for Revision {
    fn drop(&mut self) {
        self.notify();
    }
}

#[derive(Clone)]
struct Dependency {
    name: Option<Rc<str>>,
    revision: Weak<Revision>,
    seen: u64,
}

/// Owns property writes and cleanup registrations, independently of layout.
pub struct Scope {
    parent: Option<Disposal>,
    lifetime: Rc<Lifetime>,
}
struct Lifetime {
    active: Cell<bool>,
    next: Cell<u64>,
    cleanups: RefCell<BTreeMap<u64, Box<dyn FnOnce()>>>,
}
impl Default for Scope {
    fn default() -> Self {
        Self {
            parent: None,
            lifetime: Rc::new(Lifetime {
                active: Cell::new(true),
                next: Cell::new(0),
                cleanups: RefCell::new(BTreeMap::new()),
            }),
        }
    }
}
impl Scope {
    pub fn new() -> Self {
        Self::default()
    }
    /// Run once at disposal. Use token().on_dispose for a removable registration.
    pub fn on_dispose(&self, cleanup: impl FnOnce() + 'static) {
        if self.lifetime.active.get() {
            self.lifetime.register(cleanup);
        } else {
            cleanup();
        }
    }
    pub fn token(&self) -> ScopeToken {
        ScopeToken(Rc::downgrade(&self.lifetime))
    }
    pub fn named_property<T>(&self, name: impl Into<String>, value: T) -> Property<T> {
        let mut property = self.property(value);
        property.name = Some(Rc::from(name.into()));
        property
    }
    pub fn property<T>(&self, value: T) -> Property<T> {
        self.token().property(value)
    }
}
impl Lifetime {
    fn register(&self, cleanup: impl FnOnce() + 'static) -> u64 {
        let id = self.next.get();
        self.next
            .set(id.checked_add(1).expect("scope registration IDs exhausted"));
        self.cleanups.borrow_mut().insert(id, Box::new(cleanup));
        id
    }
    fn dispose(&self) {
        if !self.active.replace(false) {
            return;
        }
        let cleanups = self.cleanups.take();
        for cleanup in cleanups.into_values() {
            cleanup();
        }
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        self.lifetime.dispose();
    }
}
/// Weak lifetime capability; retaining it does not keep a component alive.
#[derive(Clone)]
pub struct ScopeToken(Weak<Lifetime>);
impl ScopeToken {
    /// A child cannot outlive its parent, even when a region handle escapes.
    pub fn child(&self) -> Scope {
        let mut scope = Scope::new();
        let lifetime = Rc::downgrade(&scope.lifetime);
        scope.parent = Some(self.on_dispose(move || {
            if let Some(life) = lifetime.upgrade() {
                life.dispose();
            }
        }));
        scope
    }
    /// Create a property with this scope's lifetime. An expired scope yields
    /// a readable property whose writes return `WriteError::Disposed`.
    pub fn property<T>(&self, value: T) -> Property<T> {
        Property {
            name: None,
            value: Rc::new(RefCell::new(value)),
            revision: Rc::default(),
            owner: self.clone(),
        }
    }
    pub fn is_alive(&self) -> bool {
        self.0.upgrade().is_some_and(|life| life.active.get())
    }
    /// Register cleanup and keep the returned registration as long as needed.
    /// Dropping the registration unregisters it without executing the cleanup.
    /// If already disposed, cleanup executes immediately.
    pub fn on_dispose(&self, cleanup: impl FnOnce() + 'static) -> Disposal {
        if let Some(life) = self.0.upgrade()
            && life.active.get()
        {
            let id = life.register(cleanup);
            Disposal {
                scope: self.clone(),
                id,
            }
        } else {
            cleanup();
            Disposal {
                scope: self.clone(),
                id: 0,
            }
        }
    }
}
pub struct Disposal {
    scope: ScopeToken,
    id: u64,
}
impl Drop for Disposal {
    fn drop(&mut self) {
        if let Some(life) = self.scope.0.upgrade() {
            let removed = life.cleanups.borrow_mut().remove(&self.id);
            drop(removed);
        }
    }
}

/// A stale handle remains readable, but cannot write after its owner is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteError {
    Disposed,
    DuringObservation,
}
impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for WriteError {}

pub struct Property<T> {
    name: Option<Rc<str>>,
    value: Rc<RefCell<T>>,
    revision: Rc<Revision>,
    owner: ScopeToken,
}
impl<T> Clone for Property<T> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            value: self.value.clone(),
            revision: self.revision.clone(),
            owner: self.owner.clone(),
        }
    }
}
impl<T: Clone + 'static> Property<T> {
    pub fn get(&self) -> T {
        READS.with_borrow_mut(|frames| {
            if let Some(reads) = frames.last_mut() {
                reads.push(Dependency {
                    name: self.name.clone(),
                    revision: Rc::downgrade(&self.revision),
                    seen: self.revision.version.get(),
                });
            }
        });
        self.value.borrow().clone()
    }
    /// Expose observation without granting write authority.
    pub fn read_only(&self) -> Read<T> {
        let property = self.clone();
        Read(Rc::new(move || property.get()))
    }
}
fn check_write() -> Result<(), WriteError> {
    if READS.with_borrow(|frames| !frames.is_empty())
        || COMPUTING.with_borrow(|stack| !stack.is_empty())
    {
        return Err(WriteError::DuringObservation);
    }
    Ok(())
}
impl<T> AsRef<Property<T>> for Property<T> {
    fn as_ref(&self) -> &Property<T> {
        self
    }
}
impl<T: PartialEq> Property<T> {
    pub fn set(&self, value: T) -> Result<bool, WriteError> {
        if !self.owner.is_alive() {
            return Err(WriteError::Disposed);
        }
        check_write()?;
        let changed = self.replace(value);
        if changed {
            self.revision.notify();
        }
        Ok(changed)
    }
    fn replace(&self, value: T) -> bool {
        let mut current = self.value.borrow_mut();
        if *current == value {
            return false;
        }
        *current = value;
        drop(current);
        self.revision
            .version
            .set(self.revision.version.get().wrapping_add(1));
        true
    }
}

struct Pending {
    owner: ScopeToken,
    revision: Rc<Revision>,
    apply: Box<dyn FnOnce() -> bool>,
}
/// Staged writes, deduplicated by property identity. Reads during staging see
/// the old values. Direct writes outside this object are not part of the batch.
pub struct Batch(BTreeMap<*const Revision, Pending>);
impl Batch {
    pub fn set<T: PartialEq + 'static>(&mut self, target: &impl AsRef<Property<T>>, value: T) {
        let property = target.as_ref().clone();
        self.0.insert(
            Rc::as_ptr(&property.revision),
            Pending {
                owner: property.owner.clone(),
                revision: property.revision.clone(),
                apply: Box::new(move || property.replace(value)),
            },
        );
    }
}
/// Validate all owners before committing; notify only after the final values
/// are installed. Returns the number of distinct changed properties.
pub fn batch(stage: impl FnOnce(&mut Batch)) -> Result<usize, WriteError> {
    check_write()?;
    let mut writes = Batch(BTreeMap::new());
    stage(&mut writes);
    if writes.0.values().any(|write| !write.owner.is_alive()) {
        return Err(WriteError::Disposed);
    }
    let changed: Vec<_> = writes
        .0
        .into_values()
        .filter_map(|write| (write.apply)().then_some(write.revision))
        .collect();
    for revision in &changed {
        revision.notify();
    }
    Ok(changed.len())
}

/// Read-only source, including an adapter to an external observable model.
/// Adapters must read tracked properties to participate in invalidation.
pub struct Read<T>(Rc<dyn Fn() -> T>);
impl<T> Clone for Read<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T: 'static> Read<T> {
    pub fn get(&self) -> T {
        (self.0)()
    }
    pub fn map<U: 'static>(&self, map: impl Fn(T) -> U + 'static) -> Computed<U> {
        let source = self.clone();
        Computed::new(move || map(source.get()))
    }
}

/// Pure, read-only derivation. Dependencies are discovered on each read,
/// including conditional dependencies. No side effects or writes are allowed.
/// Recursive computations panic with a cycle diagnostic instead of overflowing.
pub struct Computed<T>(Read<T>);
impl<T> Clone for Computed<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T: 'static> Computed<T> {
    pub fn new(compute: impl Fn() -> T + 'static) -> Self {
        let identity = Rc::new(());
        Self(Read(Rc::new(move || {
            let id = Rc::as_ptr(&identity) as usize;
            COMPUTING.with_borrow_mut(|stack| {
                assert!(!stack.contains(&id), "cycle in computed UI state");
                stack.push(id);
            });
            struct Pop;
            impl Drop for Pop {
                fn drop(&mut self) {
                    COMPUTING.with_borrow_mut(|stack| {
                        stack.pop();
                    });
                }
            }
            let _guard = Pop;
            compute()
        })))
    }
    pub fn get(&self) -> T {
        self.0.get()
    }
    pub fn read_only(&self) -> Read<T> {
        self.0.clone()
    }
}

/// Diagnostic explanation of a changed read dependency. Names are optional and
/// never participate in identity, lookup, or binding behavior.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateChange {
    pub name: Option<String>,
    pub previous_version: u64,
    pub current_version: Option<u64>,
}

/// Read dependencies of one view/component. Holds weak references only.
#[derive(Default)]
pub struct Observer {
    dependencies: Vec<Dependency>,
    signal: Rc<Signal>,
}
impl Drop for Observer {
    fn drop(&mut self) {
        self.disconnect();
    }
}
impl Observer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn changes(&self) -> Vec<StateChange> {
        self.dependencies
            .iter()
            .filter_map(|dependency| {
                let current = dependency
                    .revision
                    .upgrade()
                    .map(|value| value.version.get());
                (current != Some(dependency.seen)).then(|| StateChange {
                    name: dependency.name.as_ref().map(ToString::to_string),
                    previous_version: dependency.seen,
                    current_version: current,
                })
            })
            .collect()
    }
    /// The callback must only enqueue work. Rendering happens after the write batch.
    pub fn notifying(enqueue: impl Fn() + 'static) -> Self {
        Self {
            signal: Rc::new(Signal {
                enqueue: Some(Box::new(enqueue)),
                ..Default::default()
            }),
            dependencies: Vec::new(),
        }
    }
    fn disconnect(&mut self) {
        for dep in &self.dependencies {
            if let Some(revision) = dep.revision.upgrade() {
                revision
                    .readers
                    .borrow_mut()
                    .remove(&Rc::as_ptr(&self.signal));
            }
        }
    }
    pub fn is_dirty(&self) -> bool {
        self.signal.dirty.get()
    }
    /// Replace dependencies only after a successful build. Panic unwinding
    /// restores tracking and keeps the previous successful dependencies.
    pub fn observe<T>(&mut self, build: impl FnOnce() -> T) -> T {
        self.track(build, true)
    }
    /// Observe an independently refreshed component without subscribing its
    /// parent to the component's reads. The caller must refresh both observers.
    pub fn observe_isolated<T>(&mut self, build: impl FnOnce() -> T) -> T {
        self.track(build, false)
    }
    fn track<T>(&mut self, build: impl FnOnce() -> T, propagate: bool) -> T {
        READS.with_borrow_mut(|frames| frames.push(Vec::new()));
        struct Frame(bool);
        impl Drop for Frame {
            fn drop(&mut self) {
                if self.0 {
                    READS.with_borrow_mut(|frames| {
                        frames.pop();
                    });
                }
            }
        }
        let mut frame = Frame(true);
        let value = build();
        let mut dependencies = READS.with_borrow_mut(|frames| frames.pop().unwrap());
        frame.0 = false;
        dependencies.sort_by_key(|dependency| dependency.revision.as_ptr());
        dependencies.dedup_by_key(|dependency| dependency.revision.as_ptr());
        // Nested observation still contributes reads to its enclosing view.
        READS.with_borrow_mut(|frames| {
            if propagate && let Some(parent) = frames.last_mut() {
                parent.extend(dependencies.iter().cloned());
            }
        });
        self.disconnect();
        self.signal.dirty.set(false);
        for dependency in &dependencies {
            if let Some(revision) = dependency.revision.upgrade() {
                revision
                    .readers
                    .borrow_mut()
                    .insert(Rc::as_ptr(&self.signal), Rc::downgrade(&self.signal));
            } else {
                self.signal.invalidate();
            }
        }
        self.dependencies = dependencies;
        value
    }
}

#[cfg(test)]
mod tests;
