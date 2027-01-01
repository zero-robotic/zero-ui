//! Synchronous, UI-thread signals. Only the emitter owns the listeners.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use zui_core::state::{Disposal, ScopeToken};

type Slot<M, T> = Rc<dyn Fn(&mut M, T)>;
type Subscribe<M, T> = dyn Fn(ScopeToken, Slot<M, T>) -> Connection;

/// Explicit cancellation. Ignoring this handle keeps the connection scoped.
#[derive(Clone)]
pub struct Connection(Rc<dyn Fn()>);
impl Connection {
    pub fn disconnect(&self) {
        (self.0)()
    }
}

/// Read-only endpoint. Adapters run in the source's dispatch, without extra routes.
pub struct Signal<M, T>(Rc<Subscribe<M, T>>);
impl<M, T> Clone for Signal<M, T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<M: 'static, T: 'static> Signal<M, T> {
    pub fn connect(&self, owner: ScopeToken, slot: impl Fn(&mut M, T) + 'static) -> Connection {
        (self.0)(owner, Rc::new(slot))
    }
    pub fn map<U: 'static>(self, map: impl Fn(T) -> U + 'static) -> Signal<M, U> {
        let map = Rc::new(map);
        Signal(Rc::new(move |owner, slot| {
            let map = map.clone();
            self.connect(owner, move |model, value| slot(model, map(value)))
        }))
    }
    pub fn filter(self, keep: impl Fn(&T) -> bool + 'static) -> Self {
        let keep = Rc::new(keep);
        Self(Rc::new(move |owner, slot| {
            let keep = keep.clone();
            self.connect(owner, move |model, value| {
                if keep(&value) {
                    slot(model, value)
                }
            })
        }))
    }
}
struct Listener<M, T> {
    active: Rc<Cell<bool>>,
    slot: Slot<M, T>,
    _cleanup: Disposal,
}
type Listeners<M, T> = Rc<Vec<Rc<Listener<M, T>>>>;
struct Channel<M, T> {
    listeners: RefCell<Listeners<M, T>>,
    _cleanup: Disposal,
    emitting: Cell<bool>,
    owner: ScopeToken,
}
/// Typed sender for composite controls. Recursive emission on the same channel is suppressed.
pub struct Emitter<M, T>(Rc<Channel<M, T>>);
impl<M: 'static, T: Clone + 'static> Emitter<M, T> {
    pub fn new(owner: ScopeToken) -> Self {
        Self(Rc::new_cyclic(|weak: &std::rc::Weak<Channel<M, T>>| {
            let source = weak.clone();
            let cleanup = owner.on_dispose(move || {
                if let Some(source) = source.upgrade() {
                    drop(source.listeners.take());
                }
            });
            Channel {
                listeners: Default::default(),
                emitting: Cell::new(false),
                owner,
                _cleanup: cleanup,
            }
        }))
    }
    pub fn signal(&self) -> Signal<M, T> {
        let weak = Rc::downgrade(&self.0);
        Signal(Rc::new(move |owner, slot| {
            let Some(channel) = weak
                .upgrade()
                .filter(|c| c.owner.is_alive() && owner.is_alive())
            else {
                return Connection(Rc::new(|| {}));
            };
            let active = Rc::new(Cell::new(true));
            let flag = active.clone();
            let source = weak.clone();
            let handle = Connection(Rc::new(move || {
                if flag.replace(false)
                    && let Some(channel) = source.upgrade()
                {
                    let mut list = channel.listeners.borrow_mut();
                    let listeners = Rc::make_mut(&mut list);
                    let removed = listeners
                        .iter()
                        .position(|l| Rc::ptr_eq(&l.active, &flag))
                        .map(|i| listeners.remove(i));
                    drop(list);
                    drop(removed);
                }
            }));
            let cleanup = handle.clone();
            let listener = Listener {
                active,
                slot,
                _cleanup: owner.on_dispose(move || cleanup.disconnect()),
            };
            Rc::make_mut(&mut channel.listeners.borrow_mut()).push(Rc::new(listener));
            handle
        }))
    }
    /// A weak target for forwarding a signal without keeping the receiver alive.
    pub fn forward(&self) -> impl Fn(&mut M, T) + use<M, T> {
        let target = Rc::downgrade(&self.0);
        move |model, value| {
            if let Some(channel) = target.upgrade() {
                Self(channel).emit(model, value)
            }
        }
    }
    pub fn emit(&self, model: &mut M, value: T) {
        if self.0.emitting.replace(true) {
            return;
        }
        struct Reset<'a>(&'a Cell<bool>);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.set(false)
            }
        }
        let _reset = Reset(&self.0.emitting);
        let listeners = self.0.listeners.borrow().clone();
        let Some((last, preceding)) = listeners.split_last() else {
            return;
        };
        for listener in preceding {
            if listener.active.get() && self.0.owner.is_alive() {
                (listener.slot)(model, value.clone());
            }
        }
        if last.active.get() && self.0.owner.is_alive() {
            (last.slot)(model, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zui_core::state::Scope;
    #[test]
    fn ordered_delivery_allows_disconnect_during_emit() {
        let scope = Scope::new();
        let sender = Emitter::<Vec<u32>, u32>::new(scope.token());
        let signal = sender.signal();
        let next = Rc::new(std::cell::OnceCell::<Connection>::new());
        let cancel = next.clone();
        signal.connect(scope.token(), move |log, n| {
            log.push(n);
            cancel.get().unwrap().disconnect()
        });
        assert!(
            next.set(signal.connect(scope.token(), |_, _| panic!("disconnected")))
                .is_ok()
        );
        signal
            .filter(|n| *n > 1)
            .map(|n| n * 10)
            .connect(scope.token(), |log, n| log.push(n));
        let mut log = vec![];
        sender.emit(&mut log, 1);
        sender.emit(&mut log, 2);
        assert_eq!(log, [1, 2, 20]);
    }
    #[test]
    fn either_scope_releases_captures_and_forwarding_breaks_cycles() {
        let sender = Scope::new();
        let receiver = Scope::new();
        let a = Emitter::<Vec<i32>, i32>::new(sender.token());
        let b = Emitter::new(receiver.token());
        a.signal().connect(receiver.token(), b.forward());
        b.signal().connect(sender.token(), a.forward());
        let capture = Rc::new(());
        let weak = Rc::downgrade(&capture);
        b.signal().connect(sender.token(), move |log, v| {
            let _ = &capture;
            log.push(v)
        });
        let mut log = vec![];
        a.emit(&mut log, 4);
        assert_eq!(log, [4]);
        drop(receiver);
        assert!(weak.upgrade().is_none());
        a.emit(&mut log, 5);
        b.emit(&mut log, 6);
        assert_eq!(log, [4]);
        let capture = Rc::new(());
        let weak = Rc::downgrade(&capture);
        let child = Scope::new();
        a.signal().connect(child.token(), move |_, _| {
            let _ = &capture;
        });
        drop(child);
        assert!(weak.upgrade().is_none());
    }
}
