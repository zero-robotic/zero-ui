use crate::api::view::{ChildOwnership, Key};
use crate::api::{
    layout::{LayoutBox, LayoutError, LayoutKind, LayoutStyle},
    widget::{Invalidation, Lifecycle, Widget},
};
use alloc::{
    boxed::Box,
    collections::{BTreeMap, BTreeSet},
    vec,
    vec::Vec,
};
use core::{any::Any, fmt};
use zui_render::types::{NodeId, Size};

pub(crate) struct Node {
    pub capabilities: crate::api::widget::WidgetCapabilities,
    pub needs_prepare: bool,
    /// Index into the current layout pass, verified against the emitted node ID.
    pub layout_output: usize,
    pub marker: Option<crate::api::view::ViewMarker>,
    pub key: Option<Key>,
    pub layout_cache_key: crate::api::layout::LayoutCacheKey,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub child_ownership: ChildOwnership,
    pub layout_tag: Option<crate::api::widget::LayoutTag>,
    pub style: LayoutStyle,
    pub widget: Box<dyn Widget>,
    pub layout: LayoutBox,
    pub clip: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TreeLimits {
    pub max_nodes: usize,
    pub max_depth: usize,
}
impl Default for TreeLimits {
    fn default() -> Self {
        Self {
            max_nodes: 10_000,
            max_depth: 128,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeError {
    MissingNode(NodeId),
    NotFocusable(NodeId),
    RootMutation,
    OverlappingSubtrees,
    LeafHasChildren,
    InvalidOrder,
    ConflictingChildOwnership,
    ChildLayoutDidNotConverge,
    Cycle,
    BudgetExceeded,
    IdentityExhausted,
    TypeMismatch(NodeId),
    LayoutRequired,
    Layout(LayoutError),
    IncompleteLayout,
    DuplicateKey(Key),
    InvalidInput,
    InvalidTextInputArea(NodeId),
    InvalidChildViewport(NodeId),
    InvalidRevealArea(NodeId),
    InvalidAnimationDeadline(NodeId),
    UnsupportedInput,
}
impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "widget tree error: {self:?}")
    }
}
impl core::error::Error for TreeError {}
impl From<LayoutError> for TreeError {
    fn from(e: LayoutError) -> Self {
        Self::Layout(e)
    }
}

/// IDs are scoped to one tree and never reused during its lifetime. Topology can
/// only change through validated operations; callers cannot mutate child arrays.
pub struct Tree {
    pub(crate) markers: BTreeSet<(crate::api::view::ViewMarker, NodeId)>,
    pub(crate) animation_nodes: BTreeSet<NodeId>,
    pub(crate) scope_candidates: Option<Vec<NodeId>>,
    pub(crate) presentation_cache: crate::tree::presentation::PresentationCache,
    pub(crate) layout_version: Option<crate::api::layout::LayoutCacheKey>,
    pub(crate) layout_changes: BTreeSet<NodeId>,
    pub(crate) paint_dirty: BTreeSet<NodeId>,
    pub(crate) render_tree: super::retained::RenderTree,
    pub(crate) events: crate::tree::event::EventState,
    pub(crate) nodes: BTreeMap<NodeId, Node>,
    pub(crate) root: NodeId,
    pub(crate) next_id: u64,
    pub(crate) limits: TreeLimits,
    pub(crate) dirty: Invalidation,
    pub(crate) viewport: Option<Size>,
    pub(crate) text_epoch: Option<u64>,
    pub(crate) focus_scopes: Vec<(NodeId, Option<NodeId>)>,
}
impl Tree {
    pub fn new(
        widget: impl Widget,
        style: LayoutStyle,
        limits: TreeLimits,
    ) -> Result<Self, TreeError> {
        if limits.max_nodes == 0 || limits.max_depth == 0 {
            return Err(TreeError::BudgetExceeded);
        }
        let root = NodeId(1);
        let mut widget: Box<dyn Widget> = Box::new(widget);
        widget.lifecycle(root, Lifecycle::Mounted);
        let node = Node {
            marker: None,
            key: None,
            capabilities: widget.capabilities(),
            needs_prepare: true,
            layout_output: 0,
            layout_cache_key: Default::default(),
            parent: None,
            children: Vec::new(),
            child_ownership: ChildOwnership::Declarative,
            layout_tag: None,
            style,
            widget,
            layout: LayoutBox::default(),
            clip: false,
        };
        let mut tree = Self {
            animation_nodes: BTreeSet::new(),
            markers: BTreeSet::new(),
            scope_candidates: None,
            presentation_cache: Default::default(),
            paint_dirty: BTreeSet::new(),
            layout_version: None,
            layout_changes: Default::default(),
            render_tree: Default::default(),
            events: Default::default(),
            nodes: BTreeMap::from([(root, node)]),
            root,
            next_id: 2,
            limits,
            dirty: Invalidation::Layout,
            viewport: None,
            text_epoch: None,
            focus_scopes: Vec::new(),
        };
        tree.register_callbacks(root);
        Ok(tree)
    }
    pub(crate) fn register_callbacks(&mut self, id: NodeId) {
        if let Some(marker) = &self.nodes[&id].marker {
            self.markers.insert((marker.clone(), id));
        }
        let capabilities = self.nodes[&id].capabilities;
        if capabilities.animation {
            self.animation_nodes.insert(id);
        }
        if capabilities.focus_scope {
            self.scope_candidates = None;
        }
    }

    pub(crate) fn unmount(&mut self, id: NodeId) {
        // Focus/capture cancellation may invalidate this node one last time.
        self.detach_input(id);
        self.paint_dirty.remove(&id);
        self.render_tree.remove(id);
        self.animation_nodes.remove(&id);
        if self.nodes[&id].capabilities.focus_scope {
            self.scope_candidates = None;
        }
        let mut node = self.nodes.remove(&id).expect("mounted node");
        if let Some(marker) = node.marker.take() {
            self.markers.remove(&(marker, id));
        }
        node.widget.lifecycle(id, Lifecycle::Unmounted);
    }

    pub(crate) fn invalidate_node(&mut self, id: NodeId, change: Invalidation) {
        if change == Invalidation::None {
            return;
        }
        let node = self.nodes.get_mut(&id).expect("mounted node");
        if change == Invalidation::Layout {
            self.layout_changes.insert(id);
            node.needs_prepare = true;
            node.layout_cache_key = Default::default();
        }
        if change == Invalidation::Layout || node.capabilities.dynamic_viewport {
            self.presentation_cache.invalidate();
        }
        self.paint_dirty.insert(id);
        self.dirty = self.dirty.max(change);
    }

    pub fn root(&self) -> NodeId {
        self.root
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }
    pub fn invalidation(&self) -> Invalidation {
        self.dirty
    }
    /// Use for external resource changes or replacing the injected layout service.
    pub fn invalidate(&mut self, invalidation: Invalidation) {
        if invalidation != Invalidation::None {
            self.presentation_cache.invalidate();
            self.render_tree.clear();
        }
        if invalidation == Invalidation::Layout {
            self.layout_version = None;
            for node in self.nodes.values_mut() {
                node.layout_cache_key = Default::default();
                node.needs_prepare = true;
            }
        }
        self.dirty = self.dirty.max(invalidation);
    }
    pub fn set_paint_cache_budget(&mut self, bytes: usize) {
        self.render_tree.clear();
        self.render_tree.budget = bytes;
    }
    pub fn paint_cache_stats(&self) -> crate::tree::PaintCacheStats {
        self.render_tree.stats
    }
    pub fn children(&self, id: NodeId) -> Result<&[NodeId], TreeError> {
        Ok(&self.get(id)?.children)
    }
    pub fn parent(&self, id: NodeId) -> Result<Option<NodeId>, TreeError> {
        Ok(self.get(id)?.parent)
    }
    pub fn key(&self, id: NodeId) -> Result<Option<&Key>, TreeError> {
        Ok(self.get(id)?.key.as_ref())
    }
    /// Resolve an unambiguous mounted association without a tree walk.
    pub fn node_for_marker(&self, marker: &crate::api::view::ViewMarker) -> Option<NodeId> {
        let mut matches = self
            .markers
            .range((marker.clone(), NodeId(0))..=(marker.clone(), NodeId(u64::MAX)));
        let id = matches.next()?.1;
        matches.next().is_none().then_some(id)
    }
    /// Read an opaque upper-layer association without interpreting its meaning.
    pub fn view_marker(
        &self,
        id: NodeId,
    ) -> Result<Option<&crate::api::view::ViewMarker>, TreeError> {
        Ok(self.get(id)?.marker.as_ref())
    }
    pub fn style(&self, id: NodeId) -> Result<&LayoutStyle, TreeError> {
        Ok(&self.get(id)?.style)
    }
    pub(crate) fn get(&self, id: NodeId) -> Result<&Node, TreeError> {
        self.nodes.get(&id).ok_or(TreeError::MissingNode(id))
    }
    pub(crate) fn depth(&self, mut id: NodeId) -> usize {
        let mut depth = 1;
        while let Some(parent) = self.nodes[&id].parent {
            depth += 1;
            id = parent;
        }
        depth
    }
    pub(crate) fn subtree(&self, id: NodeId) -> Vec<NodeId> {
        let mut pending = vec![id];
        let mut result = Vec::new();
        while let Some(id) = pending.pop() {
            result.push(id);
            pending.extend(self.nodes[&id].children.iter().rev().copied());
        }
        result
    }
    pub fn insert(
        &mut self,
        parent: NodeId,
        index: usize,
        widget: impl Widget,
        style: LayoutStyle,
    ) -> Result<NodeId, TreeError> {
        let node = self.get(parent)?;
        if node.style.kind == LayoutKind::Leaf {
            return Err(TreeError::LeafHasChildren);
        }
        if index > node.children.len() {
            return Err(TreeError::InvalidOrder);
        }
        if self.nodes.len() >= self.limits.max_nodes || self.depth(parent) >= self.limits.max_depth
        {
            return Err(TreeError::BudgetExceeded);
        }
        let next = self
            .next_id
            .checked_add(1)
            .ok_or(TreeError::IdentityExhausted)?;
        let id = NodeId(self.next_id);
        let mut widget: Box<dyn Widget> = Box::new(widget);
        widget.lifecycle(id, Lifecycle::Mounted);
        self.nodes.insert(
            id,
            Node {
                marker: None,
                key: None,
                capabilities: widget.capabilities(),
                needs_prepare: true,
                layout_output: 0,
                layout_cache_key: Default::default(),
                parent: Some(parent),
                children: Vec::new(),
                child_ownership: ChildOwnership::Declarative,
                layout_tag: None,
                style,
                widget,
                layout: LayoutBox::default(),
                clip: false,
            },
        );
        self.nodes
            .get_mut(&parent)
            .expect("validated parent")
            .children
            .insert(index, id);
        self.register_callbacks(id);
        self.next_id = next;
        self.invalidate_node(parent, Invalidation::Layout);
        Ok(id)
    }
    pub fn set_style(&mut self, id: NodeId, style: LayoutStyle) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode(id))?;
        if style.kind == LayoutKind::Leaf
            && (!node.children.is_empty() || node.child_ownership == ChildOwnership::Widget)
        {
            return Err(TreeError::LeafHasChildren);
        }
        if node.style != style {
            node.style = style;
            self.invalidate_node(id, Invalidation::Layout);
        }
        Ok(())
    }
    pub fn set_clip(&mut self, id: NodeId, clip: bool) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode(id))?;
        if node.clip != clip {
            node.clip = clip;
            self.invalidate_node(id, Invalidation::Paint);
        }
        Ok(())
    }
    /// Generic typed access is chosen by the caller; core has no concrete widget branches.
    /// The caller must declare whether its change affects measurement or only paint.
    pub fn update_widget<W: Widget>(
        &mut self,
        id: NodeId,
        invalidation: Invalidation,
        update: impl FnOnce(&mut W),
    ) -> Result<(), TreeError> {
        let node = self.nodes.get_mut(&id).ok_or(TreeError::MissingNode(id))?;
        let widget = (node.widget.as_mut() as &mut dyn Any)
            .downcast_mut::<W>()
            .ok_or(TreeError::TypeMismatch(id))?;
        update(widget);
        self.invalidate_node(id, invalidation);
        self.prune_input();
        Ok(())
    }
    pub fn reorder(&mut self, parent: NodeId, order: &[NodeId]) -> Result<(), TreeError> {
        let node = self.get(parent)?;
        let requested: BTreeSet<_> = order.iter().copied().collect();
        let existing: BTreeSet<_> = node.children.iter().copied().collect();
        if requested.len() != order.len() || requested != existing {
            return Err(TreeError::InvalidOrder);
        }
        if node.children != order {
            self.scope_candidates = None;
            self.invalidate_node(parent, Invalidation::Layout);
            self.nodes
                .get_mut(&parent)
                .expect("validated parent")
                .children = order.to_vec();
        }
        Ok(())
    }
    /// Move a whole subtree, preserving IDs and widget state. `index` addresses
    /// the destination child list after removing the source when parent is unchanged.
    pub fn reparent(&mut self, id: NodeId, parent: NodeId, index: usize) -> Result<(), TreeError> {
        let old = self.get(id)?.parent.ok_or(TreeError::RootMutation)?;
        let destination = self.get(parent)?;
        if let Some(key) = &self.get(id)?.key
            && destination
                .children
                .iter()
                .any(|child| *child != id && self.nodes[child].key.as_ref() == Some(key))
        {
            return Err(TreeError::DuplicateKey(key.clone()));
        }
        if destination.style.kind == LayoutKind::Leaf {
            return Err(TreeError::LeafHasChildren);
        }
        let subtree = self.subtree(id);
        if subtree.contains(&parent) {
            return Err(TreeError::Cycle);
        }
        if index > destination.children.len() - usize::from(old == parent) {
            return Err(TreeError::InvalidOrder);
        }
        let height = subtree
            .iter()
            .map(|&child| self.depth(child) - self.depth(id) + 1)
            .max()
            .unwrap_or(1);
        if self.depth(parent) + height > self.limits.max_depth {
            return Err(TreeError::BudgetExceeded);
        }
        self.nodes
            .get_mut(&old)
            .expect("validated parent")
            .children
            .retain(|&child| child != id);
        self.nodes
            .get_mut(&parent)
            .expect("validated parent")
            .children
            .insert(index, id);
        self.nodes.get_mut(&id).expect("validated node").parent = Some(parent);
        self.scope_candidates = None;
        self.invalidate_node(old, Invalidation::Layout);
        self.invalidate_node(parent, Invalidation::Layout);
        Ok(())
    }
    pub fn remove(&mut self, id: NodeId) -> Result<(), TreeError> {
        let parent = self.get(id)?.parent.ok_or(TreeError::RootMutation)?;
        let subtree = self.subtree(id);
        self.invalidate_node(parent, Invalidation::Layout);
        self.nodes
            .get_mut(&parent)
            .expect("validated parent")
            .children
            .retain(|&child| child != id);
        for id in subtree.into_iter().rev() {
            self.unmount(id);
        }
        Ok(())
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        if self.nodes.is_empty() {
            return;
        }
        for id in self.subtree(self.root).into_iter().rev() {
            self.detach_input(id);
            if let Some(mut node) = self.nodes.remove(&id) {
                node.widget.lifecycle(id, Lifecycle::Unmounted);
            }
        }
    }
}
