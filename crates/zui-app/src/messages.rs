//! Application-local routes for typed messages produced by declarative controls.

use crate::ViewContext;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    panic::Location,
};
use zui_api::{
    action::{ActionEvent, ActionId, WidgetAction},
    view::{Key, View, ViewMarker},
};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct RouteKey {
    scope: Vec<Key>,
    site: (&'static str, u32, u32),
    key: Option<Key>,
}

type MapMessage<M> = dyn Fn(&WidgetAction) -> Option<M>;

struct Route<M> {
    marker: ViewMarker,
    map: Box<MapMessage<M>>,
}

struct Routes<M> {
    ids: BTreeMap<RouteKey, ActionId>,
    handlers: BTreeMap<ActionId, Route<M>>,
}

impl<M> Default for Routes<M> {
    fn default() -> Self {
        Self {
            ids: BTreeMap::new(),
            handlers: BTreeMap::new(),
        }
    }
}

/// A staged routing table. Only publish it after the corresponding View
/// reconciliation succeeds. Routes outside the new description are retired.
pub struct MessageRoutes<M> {
    active: Routes<M>,
    pending: RefCell<Option<Routes<M>>>,
    next: Cell<u64>,
}

impl<M> Default for MessageRoutes<M> {
    fn default() -> Self {
        Self {
            active: Routes::default(),
            pending: RefCell::new(None),
            next: Cell::new(u64::MAX),
        }
    }
}

impl<M> MessageRoutes<M> {
    pub fn build(&self, describe: impl FnOnce(&MessageBuilder<'_, M>) -> View) -> View {
        let pending = RefCell::new(Routes::default());
        let view = describe(&MessageBuilder {
            routes: self,
            pending: &pending,
            scope: Vec::new(),
        });
        self.pending.replace(Some(pending.into_inner()));
        view
    }

    pub fn commit(&mut self) {
        if let Some(pending) = self.pending.get_mut().take() {
            self.active = pending;
        }
    }

    pub fn clear(&mut self) {
        self.pending.get_mut().take();
        self.active = Routes::default();
    }

    pub fn resolve(&self, event: &ActionEvent, view: &ViewContext<'_>) -> Option<M> {
        let route = self.active.handlers.get(&event.action.id)?;
        let mut source = Some(event.source);
        while let Some(node) = source {
            if view.tree.view_marker(node).ok()? == Some(&route.marker) {
                return (route.map)(&event.action);
            }
            source = view.parent(node).ok()?;
        }
        None
    }
}

pub struct MessageBuilder<'a, M> {
    routes: &'a MessageRoutes<M>,
    pending: &'a RefCell<Routes<M>>,
    scope: Vec<Key>,
}

impl<M: 'static> MessageBuilder<'_, M> {
    pub fn scoped<R>(&self, key: Key, describe: impl FnOnce(&Self) -> R) -> R {
        let mut scope = self.scope.clone();
        scope.push(key);
        describe(&Self { scope, ..*self })
    }

    pub fn attach<E: 'static>(
        &self,
        site: &'static Location<'static>,
        key: Option<Key>,
        build: impl FnOnce(ActionId) -> View,
        map: impl Fn(&E) -> Option<M> + 'static,
    ) -> View {
        self.attach_action(site, key, build, move |action| {
            action.payload::<E>().and_then(&map)
        })
    }

    pub fn attach_action(
        &self,
        site: &'static Location<'static>,
        key: Option<Key>,
        build: impl FnOnce(ActionId) -> View,
        map: impl Fn(&WidgetAction) -> Option<M> + 'static,
    ) -> View {
        let route_key = RouteKey {
            scope: self.scope.clone(),
            site: (site.file(), site.line(), site.column()),
            key: key.clone(),
        };
        assert!(
            !self.pending.borrow().ids.contains_key(&route_key),
            "duplicate message route at {site}; use distinct business keys for repeated controls"
        );
        let (id, marker) = if let Some(id) = self.routes.active.ids.get(&route_key) {
            (*id, self.routes.active.handlers[id].marker.clone())
        } else {
            let id = self.routes.next.get();
            self.routes
                .next
                .set(id.checked_sub(1).expect("message route IDs exhausted"));
            (ActionId(id), ViewMarker::default())
        };
        let mut view = build(id);
        if let Some(key) = key {
            view.key = Some(key);
        }
        let marker = view.marker.get_or_insert(marker).clone();
        let mut pending = self.pending.borrow_mut();
        assert!(
            pending.ids.insert(route_key, id).is_none(),
            "recursive message route at {site}"
        );
        pending.handlers.insert(
            id,
            Route {
                marker,
                map: Box::new(map),
            },
        );
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zui_api::{
        layout::{LayoutKind, LayoutStyle},
        view::ViewSpec,
        widget::{Invalidation, PaintContext, Widget},
    };
    use zui_core::Tree;
    use zui_paint::Painter;

    struct Empty;

    impl Widget for Empty {
        fn paint(&self, _: PaintContext, _: &mut Painter<'_>) {}
    }

    impl ViewSpec for Empty {
        type Widget = Self;
        fn build(&self) -> Self {
            Self
        }
        fn update(&self, _: &mut Self) -> Invalidation {
            Invalidation::None
        }
    }

    fn container(children: impl IntoIterator<Item = View>) -> View {
        View::new(Empty)
            .styled(LayoutStyle {
                kind: LayoutKind::Column,
                ..Default::default()
            })
            .with_children(children)
    }

    fn rows(routes: &MessageRoutes<u64>, keys: &[u64], offset: u64) -> (View, Vec<ActionId>) {
        let mut actions = Vec::new();
        let view = routes.build(|ui| {
            let rows = keys.iter().copied().map(|key| {
                ui.attach(
                    Location::caller(),
                    Some(key.into()),
                    |action| {
                        actions.push(action);
                        container([View::new(Empty)])
                    },
                    move |_: &()| Some(key + offset),
                )
            });
            container(rows)
        });
        (view, actions)
    }

    #[test]
    fn route_follows_keyed_subtrees_and_only_changes_on_commit() {
        let mut routes = MessageRoutes::default();
        let (view, ids) = rows(&routes, &[1, 2], 0);
        let mut tree = Tree::from_view(view, Default::default()).unwrap();
        routes.commit();
        let first_row = tree.children(tree.root()).unwrap()[0];
        let source = tree.children(first_row).unwrap()[0];
        let event = ActionEvent {
            source,
            action: WidgetAction::new(ids[0], ()),
        };
        assert_eq!(
            routes.resolve(&event, &ViewContext { tree: &tree }),
            Some(1)
        );
        let wrong_action = ActionEvent {
            source,
            action: WidgetAction::new(ids[1], ()),
        };
        assert_eq!(
            routes.resolve(&wrong_action, &ViewContext { tree: &tree }),
            None
        );

        let (mut rejected, _) = rows(&routes, &[1, 2], 10);
        rejected.children.push(View::new(Empty).keyed(1_u64));
        assert!(tree.reconcile(rejected).is_err());
        assert_eq!(
            routes.resolve(&event, &ViewContext { tree: &tree }),
            Some(1)
        );

        let (reordered, reordered_ids) = rows(&routes, &[2, 1], 20);
        tree.reconcile(reordered).unwrap();
        routes.commit();
        assert_eq!(reordered_ids, [ids[1], ids[0]]);
        assert_eq!(tree.children(tree.root()).unwrap()[1], first_row);
        assert_eq!(
            routes.resolve(&event, &ViewContext { tree: &tree }),
            Some(21)
        );

        let (removed, _) = rows(&routes, &[2], 0);
        tree.reconcile(removed).unwrap();
        routes.commit();
        assert_eq!(routes.resolve(&event, &ViewContext { tree: &tree }), None);

        let (remounted, remounted_ids) = rows(&routes, &[1, 2], 0);
        tree.reconcile(remounted).unwrap();
        routes.commit();
        assert_ne!(remounted_ids[0], ids[0]);
        assert_eq!(routes.resolve(&event, &ViewContext { tree: &tree }), None);
    }
}
