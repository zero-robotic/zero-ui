//! Taffy adapter for the portable ZUI layout contracts.
mod adapter;
mod style;

use std::collections::BTreeMap;
use zui_core::api::layout::{LayoutBox, LayoutEngine, LayoutError, LayoutKind, LayoutTree, NodeId};
use zui_render::types::{Rect, Size};

#[derive(Clone, Copy, Debug)]
pub struct LayoutLimits {
    pub max_nodes: usize,
    pub max_depth: usize,
    pub max_tracks_per_axis: usize,
}
impl Default for LayoutLimits {
    fn default() -> Self {
        Self {
            max_nodes: 10_000,
            max_depth: 128,
            max_tracks_per_axis: 256,
        }
    }
}

/// Uses the caller's stable IDs and topology, never a second TaffyTree.
/// Retains engine-private caches only for owners supplying stable cache keys.
#[derive(Default)]
pub struct TaffyLayout {
    limits: LayoutLimits,
    version: Option<zui_core::api::layout::LayoutCacheKey>,
    nodes: BTreeMap<NodeId, adapter::Entry>,
}
impl TaffyLayout {
    pub fn new(limits: LayoutLimits) -> Self {
        Self {
            limits,
            version: None,
            nodes: BTreeMap::new(),
        }
    }
}

impl LayoutEngine for TaffyLayout {
    fn compute(
        &mut self,
        tree: &mut dyn LayoutTree,
        root: NodeId,
        viewport: Size,
    ) -> Result<(), LayoutError> {
        if !viewport.is_valid()
            || viewport.width > f32::MAX as f64
            || viewport.height > f32::MAX as f64
        {
            return Err(LayoutError::InvalidViewport);
        }
        // Take before validation: a failed pass must never publish reusable caches.
        let mut nodes = core::mem::take(&mut self.nodes);
        let previous = self.version.take();
        let version = tree.changes().map(|journal| journal.current.clone());
        if !refresh_paths(tree, root, previous.as_ref(), &mut nodes) {
            let mut order = Vec::new();
            let mut pending = vec![(root, None, 1, false)];
            while let Some((id, parent, depth, stacked)) = pending.pop() {
                if nodes.get(&id).is_some_and(|entry| entry.visited) {
                    return Err(LayoutError::RepeatedNode(id));
                }
                if order.len() >= self.limits.max_nodes || depth > self.limits.max_depth {
                    return Err(LayoutError::BudgetExceeded);
                }
                let node = tree.node(id).ok_or(LayoutError::MissingNode(id))?;
                if node.children.len()
                    > self
                        .limits
                        .max_nodes
                        .saturating_sub(order.len() + pending.len())
                    || node.style.columns.len() > self.limits.max_tracks_per_axis
                    || node.style.rows.len() > self.limits.max_tracks_per_axis
                    || (node.style.kind == LayoutKind::Stack
                        && self.limits.max_tracks_per_axis == 0)
                {
                    return Err(LayoutError::BudgetExceeded);
                }
                if node.style.kind == LayoutKind::Leaf && !node.children.is_empty() {
                    return Err(LayoutError::InvalidStyle(id));
                }
                let ratio = tree.preferred_aspect_ratio(id);
                if ratio.is_some_and(|ratio| !ratio.is_finite() || ratio <= 0.0) {
                    return Err(LayoutError::InvalidStyle(id));
                }
                let same_style = nodes.get(&id).is_some_and(|entry| {
                    entry.source_style == *node.style
                        && entry.ratio == ratio
                        && entry.stacked == stacked
                });
                if !same_style {
                    let mut converted =
                        style::convert(node.style).ok_or(LayoutError::InvalidStyle(id))?;
                    converted.aspect_ratio = ratio;
                    // Stack placement belongs to the adapter, not public node identity.
                    if stacked {
                        converted.grid_column = taffy::Line {
                            start: taffy::style_helpers::line(1),
                            end: taffy::style_helpers::span(1),
                        };
                        converted.grid_row = converted.grid_column.clone();
                    }
                    let mut entry = adapter::Entry::new(node.style.kind, converted);
                    entry.source_style = node.style.clone();
                    entry.ratio = ratio;
                    entry.stacked = stacked;
                    nodes.insert(id, entry);
                }
                let entry = nodes.get_mut(&id).expect("prepared node");
                let key = tree.cache_key(id);
                entry.dirty = !same_style
                    || key.is_none()
                    || entry.key != key
                    || entry.children != node.children;
                entry.visited = true;
                entry.parent = parent;
                entry.key = key;
                if entry.children != node.children {
                    entry.children = node.children.to_vec();
                }
                order.push((id, parent));
                pending.extend(node.children.iter().rev().map(|child| {
                    (
                        *child,
                        Some(id),
                        depth + 1,
                        node.style.kind == LayoutKind::Stack,
                    )
                }));
            }
            nodes.retain(|_, entry| core::mem::take(&mut entry.visited));
            // Reverse traversal visits children before parents. Only dirty children
            // propagate, so unchanged siblings retain their measurement caches.
            for (id, parent) in order.into_iter().rev() {
                let entry = nodes.get_mut(&id).expect("validated node");
                if entry.dirty {
                    entry.cache.clear();
                    if let Some(parent) = parent {
                        nodes.get_mut(&parent).expect("validated parent").dirty = true;
                    }
                }
            }
        }
        let mut adapter = adapter::Adapter {
            tree,
            nodes,
            failure: None,
        };
        taffy::compute_root_layout(
            &mut adapter,
            taffy::NodeId::new(root.0),
            taffy::Size {
                width: taffy::AvailableSpace::Definite(viewport.width as f32),
                height: taffy::AvailableSpace::Definite(viewport.height as f32),
            },
        );
        if let Some(error) = adapter.failure {
            return Err(error);
        }
        // Validate everything before publishing any geometry.
        let results: Result<Vec<_>, _> = adapter
            .nodes
            .iter()
            .map(|(&id, entry)| {
                let layout = entry.layout;
                let bounds = Rect::new(
                    layout.location.x as f64,
                    layout.location.y as f64,
                    layout.size.width as f64,
                    layout.size.height as f64,
                );
                let extent = layout.scrollable_overflow_rect;
                let scroll_extent = Size::new(
                    f64::from(extent.right).max(bounds.size.width),
                    f64::from(extent.bottom).max(bounds.size.height),
                );
                if bounds.is_valid()
                    && [extent.left, extent.right, extent.top, extent.bottom]
                        .into_iter()
                        .all(f32::is_finite)
                    && scroll_extent.is_valid()
                {
                    Ok((
                        id,
                        LayoutBox {
                            bounds,
                            scroll_extent,
                        },
                    ))
                } else {
                    Err(LayoutError::InvalidResult(id))
                }
            })
            .collect();
        for (id, layout) in results? {
            adapter.tree.set_layout(id, layout);
        }
        self.nodes = adapter.nodes;
        self.version = version;
        Ok(())
    }
}

/// The previous validation remains valid only for an unchanged topology and
/// unchanged styles. Cache keys for dirty leaves and all ancestor caches must
/// be refreshed even when intrinsic measurement returns the same dimensions.
fn refresh_paths(
    tree: &dyn LayoutTree,
    root: NodeId,
    previous: Option<&zui_core::api::layout::LayoutCacheKey>,
    nodes: &mut BTreeMap<NodeId, adapter::Entry>,
) -> bool {
    let Some(journal) = tree.changes() else {
        return false;
    };
    if previous.is_none()
        || previous != journal.previous
        || nodes.len() != journal.count
        || !nodes.get(&root).is_some_and(|node| node.parent.is_none())
    {
        return false;
    }
    for &id in journal.changed {
        let (Some(entry), Some(node)) = (nodes.get(&id), tree.node(id)) else {
            return false;
        };
        if entry.children != node.children
            || entry.source_style != *node.style
            || entry.ratio != tree.preferred_aspect_ratio(id)
        {
            return false;
        }
    }
    for &id in journal.changed {
        nodes.get_mut(&id).unwrap().key = tree.cache_key(id);
        let mut cursor = Some(id);
        while let Some(current) = cursor {
            let entry = nodes.get_mut(&current).unwrap();
            entry.cache.clear();
            cursor = entry.parent;
        }
    }
    true
}
