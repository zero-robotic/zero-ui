//! UI-thread result delivery. Worker jobs receive owned snapshots, never UI
//! properties or mutable component borrows. Applications may use any executor.
use crate::app::ViewAction;
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
};
use zui_core::state::{Disposal, Property, Scope, ScopeToken};
use zui_render::platform::EventWaker;

const CAPACITY: usize = 256;
type Apply<M> = Box<dyn FnOnce(&mut M, &Handlers<M>) -> ViewAction + Send>;
type Handler<M> = dyn Fn(&mut M, Box<dyn Any>);
type Handlers<M> = RefCell<BTreeMap<u64, std::rc::Weak<Handler<M>>>>;
struct Commands<M> {
    next: Cell<u64>,
    handlers: Handlers<M>,
}

/// Reusable single-flight work. Only owned inputs and results cross threads.
pub struct Command<I> {
    start: Rc<dyn Fn(I) -> std::io::Result<bool>>,
    busy: Property<bool>,
}
impl<I> Clone for Command<I> {
    fn clone(&self) -> Self {
        Self {
            start: self.start.clone(),
            busy: self.busy.clone(),
        }
    }
}
impl<I> Command<I> {
    /// False if already running. I/O errors indicate a worker could not start.
    pub fn run(&self, input: I) -> std::io::Result<bool> {
        (self.start)(input)
    }
    pub fn is_running(&self) -> bool {
        self.busy.get()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CommandError<E> {
    Failed(E),
    Panicked,
}

struct Registration<M> {
    id: u64,
    commands: Rc<Commands<M>>,
    _handler: Rc<Handler<M>>,
}
impl<M> Drop for Registration<M> {
    fn drop(&mut self) {
        self.commands.handlers.borrow_mut().remove(&self.id);
    }
}

struct Completion<M> {
    cancelled: Arc<AtomicBool>,
    apply: Apply<M>,
}
#[derive(Default)]
struct WakeState {
    waker: Mutex<Option<Arc<dyn EventWaker>>>,
}
impl WakeState {
    fn wake(&self) {
        let waker = self.waker.lock().expect("UI wake lock poisoned").clone();
        if let Some(waker) = waker {
            let _ = waker.wake();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostError {
    Disposed,
    Full,
    Closed,
}
impl std::fmt::Display for PostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for PostError {}

/// Thread-safe sender of owned results; does not keep the component alive.
pub struct TaskSender<M> {
    sender: SyncSender<Completion<M>>,
    cancelled: Arc<AtomicBool>,
    wake: Arc<WakeState>,
}
impl<M> Clone for TaskSender<M> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            cancelled: self.cancelled.clone(),
            wake: self.wake.clone(),
        }
    }
}
impl<M: 'static> TaskSender<M> {
    /// Nonblocking, bounded delivery. A successful post is not a promise that a
    /// disposed component will apply it; cancellation is checked again on the UI.
    pub fn post(
        &self,
        apply: impl FnOnce(&mut M) -> ViewAction + Send + 'static,
    ) -> Result<(), PostError> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(PostError::Disposed);
        }
        self.sender
            .try_send(Completion {
                cancelled: self.cancelled.clone(),
                apply: Box::new(move |model, _| apply(model)),
            })
            .map_err(|error| match error {
                TrySendError::Full(_) => PostError::Full,
                TrySendError::Disconnected(_) => PostError::Closed,
            })?;
        self.wake.wake();
        Ok(())
    }

    /// The form worker has already taken a submission. Give its completion
    /// backpressure instead of dropping it when the UI queue is full.
    pub(super) fn post_waiting(
        &self,
        apply: impl FnOnce(&mut M) -> ViewAction + Send + 'static,
    ) -> Result<(), PostError> {
        self.deliver(Box::new(move |model, _| apply(model)))
    }
    fn deliver(&self, apply: Apply<M>) -> Result<(), PostError> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(PostError::Disposed);
        }
        match self.sender.try_send(Completion {
            cancelled: self.cancelled.clone(),
            apply,
        }) {
            Ok(()) => {}
            Err(TrySendError::Full(completion)) => {
                self.wake.wake();
                self.sender
                    .send(completion)
                    .map_err(|_| PostError::Closed)?;
            }
            Err(TrySendError::Disconnected(_)) => return Err(PostError::Closed),
        }
        self.wake.wake();
        Ok(())
    }
}
struct TaskLifetime {
    cancelled: Arc<AtomicBool>,
    _disposal: Disposal,
}
impl Drop for TaskLifetime {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}
/// UI-side lifetime for result delivery. Clone into components that launch work;
/// use `scoped` for children. Dropping its scope discards pending/late results.
pub struct Tasks<M> {
    sender: TaskSender<M>,
    lifetime: Rc<TaskLifetime>,
    scope: ScopeToken,
    commands: Rc<Commands<M>>,
}
impl<M> Clone for Tasks<M> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            lifetime: self.lifetime.clone(),
            scope: self.scope.clone(),
            commands: self.commands.clone(),
        }
    }
}
impl<M: 'static> Tasks<M> {
    fn attach(
        sender: SyncSender<Completion<M>>,
        wake: Arc<WakeState>,
        scope: &Scope,
        commands: Rc<Commands<M>>,
    ) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let cleanup = cancelled.clone();
        let disposal = scope
            .token()
            .on_dispose(move || cleanup.store(true, Ordering::Release));
        Self {
            sender: TaskSender {
                sender,
                wake,
                cancelled: cancelled.clone(),
            },
            scope: scope.token(),
            commands,
            lifetime: Rc::new(TaskLifetime {
                cancelled,
                _disposal: disposal,
            }),
        }
    }
    pub fn scoped(&self, scope: &Scope) -> Self {
        Self::attach(
            self.sender.sender.clone(),
            self.sender.wake.clone(),
            scope,
            self.commands.clone(),
        )
    }
    pub fn sender(&self) -> TaskSender<M> {
        self.sender.clone()
    }
    /// Keep the command handle in the component. Dropping its last clone or
    /// disposing its scope discards outstanding results. The completion may
    /// capture UI-only fields and runs on the window thread.
    pub fn command<I: Send + 'static, T: Send + 'static, E: Send + 'static>(
        &self,
        work: impl Fn(I) -> Result<T, E> + Send + Sync + 'static,
        finish: impl Fn(&mut M, Result<T, CommandError<E>>) + 'static,
    ) -> Command<I> {
        let id = self.commands.next.get();
        self.commands
            .next
            .set(id.checked_add(1).expect("command identifiers exhausted"));
        let busy = self.scope.property(false);
        let running = busy.clone();
        let handler: Rc<Handler<M>> = Rc::new(move |model, result| {
            if running.set(false).is_ok() {
                finish(
                    model,
                    *result
                        .downcast::<Result<T, CommandError<E>>>()
                        .expect("command result type"),
                );
            }
        });
        self.commands
            .handlers
            .borrow_mut()
            .insert(id, Rc::downgrade(&handler));
        let registration = Registration {
            id,
            commands: self.commands.clone(),
            _handler: handler,
        };
        let tasks = self.clone();
        let work = Arc::new(work);
        let running = busy.clone();
        Command {
            busy,
            start: Rc::new(move |input| {
                let _registration = &registration;
                if !running.set(true).map_err(std::io::Error::other)? {
                    return Ok(false);
                }
                let work = work.clone();
                let sender = tasks.sender();
                let result = std::thread::Builder::new()
                    .name("zui-command".into())
                    .spawn(move || {
                        let result =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(input)))
                                .map_err(|_| CommandError::Panicked)
                                .and_then(|out| out.map_err(CommandError::Failed));
                        let _ = sender.deliver(Box::new(move |model, handlers| {
                            let handler =
                                handlers.borrow().get(&id).and_then(std::rc::Weak::upgrade);
                            if let Some(handler) = handler {
                                handler(model, Box::new(result));
                            }
                            ViewAction::default()
                        }));
                    });
                if let Err(error) = result {
                    let _ = running.set(false);
                    return Err(error);
                }
                Ok(true)
            }),
        }
    }

    /// Convenience for blocking work. Async runtimes can instead clone `sender`
    /// and post their completion. Return ordinary Result values for task errors.
    pub fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        apply: impl FnOnce(&mut M, T) -> ViewAction + Send + 'static,
    ) -> std::io::Result<std::thread::JoinHandle<Result<(), PostError>>> {
        let sender = self.sender();
        std::thread::Builder::new()
            .name("zui-task".into())
            .spawn(move || {
                let result = work();
                sender.post(move |model| apply(model, result))
            })
    }
}

pub(super) struct Mailbox<M> {
    receiver: Receiver<Completion<M>>,
    wake: Arc<WakeState>,
    // Keep the application result scope active even if the model uses only senders.
    _tasks: Tasks<M>,
}
impl<M: 'static> Mailbox<M> {
    pub(super) fn new(scope: &Scope) -> (Self, Tasks<M>) {
        let (sender, receiver) = mpsc::sync_channel(CAPACITY);
        let wake = Arc::new(WakeState::default());
        let tasks = Tasks::attach(
            sender,
            wake.clone(),
            scope,
            Rc::new(Commands {
                next: Cell::new(0),
                handlers: RefCell::default(),
            }),
        );
        (
            Self {
                receiver,
                wake,
                _tasks: tasks.clone(),
            },
            tasks,
        )
    }
    pub(super) fn connect(&self, waker: Option<Arc<dyn EventWaker>>) {
        *self.wake.waker.lock().expect("UI wake lock poisoned") = waker;
        // Also flush results queued before a native window became available.
        self.wake.wake();
    }
    pub(super) fn disconnect(&self) {
        *self.wake.waker.lock().expect("UI wake lock poisoned") = None;
    }
    pub(super) fn drain(&self, model: &mut M) -> ViewAction {
        let mut result = ViewAction::default();
        for _ in 0..CAPACITY {
            let Ok(completion) = self.receiver.try_recv() else {
                break;
            };
            if !completion.cancelled.load(Ordering::Acquire) {
                let action = (completion.apply)(model, &self._tasks.commands.handlers);
                merge(&mut result, action);
                if result.window.exit {
                    break;
                }
            }
        }
        result
    }
}
pub(super) fn merge(target: &mut ViewAction, action: ViewAction) {
    target.rebuild |= action.rebuild;
    target.window.merge(action.window);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    struct Waker(AtomicUsize);
    impl EventWaker for Waker {
        fn wake(&self) -> Result<(), zui_render::platform::PlatformError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    }
    #[test]
    fn waiting_completion_survives_a_full_queue() {
        let scope = Scope::new();
        let (mailbox, tasks) = Mailbox::<usize>::new(&scope);
        let sender = tasks.sender();
        for _ in 0..CAPACITY {
            sender.post(|_| ViewAction::default()).unwrap();
        }
        let waker = Arc::new(Waker(AtomicUsize::new(0)));
        mailbox.connect(Some(waker.clone()));
        let worker = std::thread::spawn(move || {
            sender.post_waiting(|model| {
                *model += 1;
                ViewAction::default()
            })
        });
        let start = std::time::Instant::now();
        while waker.0.load(Ordering::Relaxed) < 2 {
            assert!(start.elapsed() < std::time::Duration::from_secs(2));
            std::thread::yield_now();
        }
        let mut completed = 0;
        mailbox.drain(&mut completed);
        worker.join().unwrap().unwrap();
        mailbox.drain(&mut completed);
        assert_eq!(completed, 1);
    }
    #[test]
    fn worker_results_run_on_ui_thread_in_order_and_wake_without_polling() {
        let scope = Scope::new();
        // The model deliberately is not Send.
        let (mailbox, tasks) = Mailbox::<Rc<RefCell<Vec<usize>>>>::new(&scope);
        let waker = Arc::new(Waker(AtomicUsize::new(0)));
        mailbox.connect(Some(waker.clone()));
        let ui_thread = std::thread::current().id();
        let sender = tasks.sender();
        std::thread::spawn(move || {
            for number in 0..3 {
                sender
                    .post(move |model| {
                        assert_eq!(std::thread::current().id(), ui_thread);
                        model.borrow_mut().push(number);
                        ViewAction::default()
                    })
                    .unwrap();
            }
        })
        .join()
        .unwrap();
        let mut model = Rc::new(RefCell::new(Vec::new()));
        mailbox.drain(&mut model);
        assert_eq!(*model.borrow(), [0, 1, 2]);
        assert!(waker.0.load(Ordering::Relaxed) >= 3);
    }
    use std::cell::RefCell;
    #[test]
    fn disposed_children_discard_queued_and_late_results() {
        let scope = Scope::new();
        let (mailbox, tasks) = Mailbox::<usize>::new(&scope);
        let child = Scope::new();
        let child_tasks = tasks.scoped(&child);
        let sender = child_tasks.sender();
        sender
            .post(|value| {
                *value += 1;
                ViewAction::default()
            })
            .unwrap();
        drop(child);
        let mut model = 0;
        mailbox.drain(&mut model);
        assert_eq!(model, 0);
        assert_eq!(
            sender.post(|_| ViewAction::default()),
            Err(PostError::Disposed)
        );
        tasks
            .sender()
            .post(|value| {
                *value += 2;
                ViewAction::default()
            })
            .unwrap();
        mailbox.drain(&mut model);
        assert_eq!(model, 2);
    }
    #[test]
    fn queue_is_bounded_and_backpressure_is_explicit() {
        let scope = Scope::new();
        let (mailbox, tasks) = Mailbox::<usize>::new(&scope);
        for _ in 0..CAPACITY {
            tasks
                .sender()
                .post(|value| {
                    *value += 1;
                    ViewAction::default()
                })
                .unwrap();
        }
        assert_eq!(
            tasks.sender().post(|_| ViewAction::default()),
            Err(PostError::Full)
        );
        let mut model = 0;
        mailbox.drain(&mut model);
        assert_eq!(model, CAPACITY);
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;
    #[test]
    fn commands_apply_ui_only_callbacks_and_discard_disposed_work() {
        let root = Scope::new();
        let (mailbox, tasks) = Mailbox::<usize>::new(&root);
        let child = Scope::new();
        let value = child.property(0);
        let out = value.clone();
        let command = tasks.scoped(&child).command(
            |v: usize| if v == 0 { Err("empty") } else { Ok(v * 2) },
            move |model, result| {
                *model += 1;
                out.set(result.unwrap_or(77)).unwrap();
            },
        );
        let mut model = 0;
        for (input, expected) in [(3, 6), (0, 77)] {
            assert!(command.run(input).unwrap());
            assert!(!command.run(input).unwrap());
            let start = std::time::Instant::now();
            while command.is_running() {
                mailbox.drain(&mut model);
                assert!(start.elapsed() < std::time::Duration::from_secs(5));
                std::thread::yield_now();
            }
            assert_eq!(value.get(), expected);
        }
        assert_eq!(model, 2);
        command.run(1).unwrap();
        drop(child);
        assert!(command.run(2).is_err());
        mailbox.drain(&mut model);
        assert_eq!(model, 2);
    }
}
