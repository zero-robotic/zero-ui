use super::{ReactiveUi, Style};
use crate::{
    api::view::Key,
    app::reactive::{Events, FieldSource, Region},
    widgets::column,
};
use std::{cell::RefCell, collections::BTreeMap};

struct Factory<M> {
    style: Style,
    events: Events<M>,
}

impl<M: 'static> Factory<M> {
    fn mount(&self, build: impl FnOnce(&ReactiveUi<'_, M>) -> Region) -> Region {
        let scope = self.events.scope().child();
        let events = self.events.scoped(&scope);
        let ui = ReactiveUi {
            scope: &scope,
            events: &events,
            style: self.style.clone(),
        };
        let root = build(&ui);
        let tasks = events.tasks().clone();
        root.map_view(move |view| {
            let _keep_scope = (&scope, &tasks);
            view
        })
    }
}

impl<M: 'static> ReactiveUi<'_, M> {
    fn factory(&self) -> Factory<M> {
        let mut style = self.style.clone();
        style.key = None;
        Factory {
            style,
            events: self.events.clone(),
        }
    }

    /// Register release of component resources. Cleanup can run during a view
    /// update, so do not mutate observed state from the callback.
    pub fn on_dispose(&self, cleanup: impl FnOnce() + 'static) {
        self.scope.on_dispose(cleanup)
    }
    /// Construct once. Removing the component drops its scope and cancels its work.
    pub fn component(&self, build: impl FnOnce(&ReactiveUi<'_, M>) -> Region) -> Region {
        let root = self.factory().mount(build);
        match self.style.key.clone() {
            Some(key) => root.map_view(move |mut v| {
                v.key = Some(key.clone());
                v
            }),
            None => root,
        }
    }

    /// A false branch unmounts the child. Showing it again creates fresh local state.
    pub fn when<S: Clone + FieldSource<Value = bool>>(
        &self,
        visible: &S,
        build: impl Fn(&ReactiveUi<'_, M>) -> Region + 'static,
    ) -> Region {
        let source = visible.clone();
        let child = RefCell::new(None);
        let factory = self.factory();
        let key = self.style.key.clone();
        Region::new(move || {
            let mut child = child.borrow_mut();
            if source.read() {
                child.get_or_insert_with(|| factory.mount(&build));
            } else {
                child.take();
            }
            let mut view = column(child.iter().map(Region::view)).build();
            view.key = key.clone();
            view
        })
    }

    /// Keys must be unique. Reordering preserves scopes. Replacing a row's input
    /// recreates its bindings; keep mutable business data in shared properties.
    pub fn for_each<
        T: Clone + PartialEq + 'static,
        S: Clone + FieldSource<Value = Vec<T>>,
        K: Into<Key>,
    >(
        &self,
        items: &S,
        key: impl Fn(&T) -> K + 'static,
        build: impl Fn(&ReactiveUi<'_, M>, &T) -> Region + 'static,
    ) -> Region {
        let source = items.clone();
        let factory = self.factory();
        let outer = self.style.key.clone();
        let rows = RefCell::new(BTreeMap::<Key, (T, Region)>::new());
        Region::new(move || {
            let mut old = rows.take();
            let mut next = BTreeMap::new();
            let views = source
                .read()
                .into_iter()
                .map(|item| {
                    let id = key(&item).into();
                    let row = match old.remove(&id) {
                        Some((prev, row)) if prev == item => row,
                        _ => {
                            let row_key = id.clone();
                            factory.mount(|ui| build(ui, &item)).map_view(move |mut v| {
                                v.key = Some(row_key.clone());
                                v
                            })
                        }
                    };
                    let view = row.view();
                    assert!(
                        next.insert(id, (item, row)).is_none(),
                        "duplicate for_each key"
                    );
                    view
                })
                .collect::<Vec<_>>();
            rows.replace(next);
            let mut view = column(views).build();
            view.key = outer.clone();
            view
        })
    }
}
