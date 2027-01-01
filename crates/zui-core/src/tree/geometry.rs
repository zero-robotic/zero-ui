use crate::api::{
    layout::{
        LayoutBox, LayoutChanges, LayoutEngine, LayoutError, LayoutNode, LayoutTree, MeasureInput,
    },
    text::{TextError, TextLayout, TextRequest, TextService},
    widget::{Invalidation, MeasureContext, PaintContext, PrepareContext},
};
use crate::tree::{Tree, TreeError, node::Node, presentation::Presentation};
use alloc::{collections::BTreeMap, vec::Vec};
use zui_render::types::{NodeId, Point, Rect, Size};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub id: NodeId,
    pub local: Point,
}

struct LayoutAdapter<'a> {
    changes: LayoutChanges<'a>,
    nodes: &'a mut BTreeMap<NodeId, Node>,
    outputs: Vec<(NodeId, LayoutBox)>,
    invalid: bool,
    text: &'a mut dyn TextService,
}
impl LayoutTree for LayoutAdapter<'_> {
    fn changes(&self) -> Option<LayoutChanges<'_>> {
        Some(LayoutChanges { ..self.changes })
    }
    fn cache_key(&self, id: NodeId) -> Option<crate::api::layout::LayoutCacheKey> {
        self.nodes
            .get(&id)
            .map(|node| node.layout_cache_key.clone())
    }
    fn preferred_aspect_ratio(&self, id: NodeId) -> Option<f32> {
        self.nodes
            .get(&id)
            .and_then(|node| node.widget.preferred_aspect_ratio())
    }
    fn node(&self, id: NodeId) -> Option<LayoutNode<'_>> {
        self.nodes.get(&id).map(|node| LayoutNode {
            style: &node.style,
            children: &node.children,
        })
    }
    fn measure(&mut self, id: NodeId, input: MeasureInput) -> Result<Size, LayoutError> {
        self.nodes
            .get_mut(&id)
            .ok_or(LayoutError::MissingNode(id))?
            .widget
            .measure(MeasureContext {
                id,
                input,
                text: self.text,
            })
    }
    fn set_layout(&mut self, id: NodeId, layout: LayoutBox) {
        let Some(node) = self.nodes.get_mut(&id) else {
            self.invalid = true;
            return;
        };
        if self
            .outputs
            .get(node.layout_output)
            .is_some_and(|(seen, _)| *seen == id)
            || !layout.bounds.is_valid()
            || !layout.scroll_extent.is_valid()
            || layout.scroll_extent.width < layout.bounds.size.width
            || layout.scroll_extent.height < layout.bounds.size.height
        {
            self.invalid = true;
        } else {
            node.layout_output = self.outputs.len();
            self.outputs.push((id, layout));
        }
    }
}

struct UnavailableText;
impl TextService for UnavailableText {
    fn font_epoch(&self) -> u64 {
        0
    }
    fn layout(&mut self, _: TextRequest<'_>) -> Result<TextLayout, TextError> {
        Err(TextError::ServiceUnavailable)
    }
}

pub(crate) fn content_bounds(node: &Node, bounds: Rect) -> Rect {
    let padding = node.style.padding;
    Rect::new(
        padding.left as f64,
        padding.top as f64,
        (bounds.size.width - padding.left as f64 - padding.right as f64).max(0.0),
        (bounds.size.height - padding.top as f64 - padding.bottom as f64).max(0.0),
    )
}

impl Tree {
    /// Returns whether geometry was recomputed. Inject any implementation of the
    /// layout contract; the runtime never imports a concrete algorithm crate.
    pub fn layout(
        &mut self,
        engine: &mut dyn LayoutEngine,
        viewport: Size,
    ) -> Result<bool, TreeError> {
        self.layout_with_text(engine, &mut UnavailableText, viewport)
    }
    /// Font epoch changes force layout. A replacement service must use a distinct
    /// epoch (or the owner must rebuild the tree) to invalidate widget text caches.
    pub fn layout_with_text(
        &mut self,
        engine: &mut dyn LayoutEngine,
        text: &mut dyn TextService,
        viewport: Size,
    ) -> Result<bool, TreeError> {
        if self.dirty == Invalidation::None
            && self.viewport == Some(viewport)
            && self.text_epoch == Some(text.font_epoch())
        {
            // Focus scope/reveal work remains observable even in a clean tree.
            self.sync_focus_scopes();
            self.reveal_pending_focus()?;
            if self.dirty == Invalidation::None {
                return Ok(false);
            }
        }
        let mut changed = false;
        // Bound callbacks even if a custom owner changes layout on every query.
        for _ in 0..16 {
            changed |= self.layout_once(engine, text, viewport)?;
            if let Err(error) = self.refresh_owned_children() {
                self.dirty = Invalidation::Layout;
                return Err(error);
            }
            if self.dirty != Invalidation::Layout {
                self.sync_focus_scopes();
                if self.dirty == Invalidation::Layout {
                    continue;
                }
                self.reveal_pending_focus()?;
                return Ok(changed);
            }
        }
        Err(TreeError::ChildLayoutDidNotConverge)
    }

    fn layout_once(
        &mut self,
        engine: &mut dyn LayoutEngine,
        text: &mut dyn TextService,
        viewport: Size,
    ) -> Result<bool, TreeError> {
        let epoch = text.font_epoch();
        if self.dirty != Invalidation::Layout
            && self.viewport == Some(viewport)
            && self.text_epoch == Some(epoch)
        {
            return Ok(false);
        }
        self.dirty = Invalidation::Layout;
        if self.text_epoch != Some(epoch) {
            self.render_tree.clear();
        }
        if !viewport.is_valid() {
            return Err(LayoutError::InvalidViewport.into());
        }
        if self.text_epoch != Some(epoch) {
            self.layout_version = None;
            for node in self.nodes.values_mut() {
                node.needs_prepare = true;
                node.layout_cache_key = Default::default();
            }
        }
        self.presentation_cache.invalidate();
        let output_count = self.nodes.len();
        let version = Default::default();
        let mut adapter = LayoutAdapter {
            changes: LayoutChanges {
                previous: self.layout_version.as_ref(),
                current: &version,
                changed: &self.layout_changes,
                count: output_count,
            },
            nodes: &mut self.nodes,
            outputs: Vec::with_capacity(output_count),
            invalid: false,
            text,
        };
        engine.compute(&mut adapter, self.root, viewport)?;
        if adapter.invalid || adapter.outputs.len() != adapter.nodes.len() {
            return Err(TreeError::IncompleteLayout);
        }
        for (&id, node) in &mut *adapter.nodes {
            let layout = adapter.outputs[node.layout_output].1;
            if node.layout != layout {
                node.needs_prepare = true;
            }
            if node.capabilities.cacheable_prepare && !node.needs_prepare {
                continue;
            }
            // Even unchanged geometry may produce new local paint after prepare.
            self.paint_dirty.insert(id);
            let content_size = content_bounds(node, layout.bounds).size;
            node.widget.prepare(PrepareContext {
                id,
                layout,
                content_size,
                text: adapter.text,
            })?;
        }
        for node in adapter.nodes.values_mut() {
            node.layout = adapter.outputs[node.layout_output].1;
            node.needs_prepare = false;
        }
        self.layout_version = Some(version);
        self.layout_changes.clear();
        self.render_tree.geometry_changed = true;
        self.viewport = Some(viewport);
        self.text_epoch = Some(epoch);
        self.dirty = Invalidation::Paint;
        self.reveal_pending_focus()?;
        if let Err(error) = self.notify_owned_children() {
            self.dirty = Invalidation::Layout;
            return Err(error);
        }
        Ok(true)
    }
    pub fn layout_box(&self, id: NodeId) -> Result<LayoutBox, TreeError> {
        self.ready()?;
        Ok(self.get(id)?.layout)
    }
    fn ready(&self) -> Result<(), TreeError> {
        if self.dirty == Invalidation::Layout {
            Err(TreeError::LayoutRequired)
        } else {
            Ok(())
        }
    }
    /// Reverse paint order, sharing the same transforms and rectangular clips.
    /// An unclipped parent may contain a hittable overflowing child.
    pub fn hit_test(&self, point: Point) -> Result<Option<Hit>, TreeError> {
        self.ready()?;
        if !point.is_finite() {
            return Ok(None);
        }
        let presentation = self.presentation()?;
        Ok(self.hit_node(self.root, point, &presentation))
    }
    pub(crate) fn hit_node(
        &self,
        id: NodeId,
        point: Point,
        presentation: &Presentation,
    ) -> Option<Hit> {
        let node = &self.nodes[&id];
        let bounds = node.layout.bounds;
        let presented = &presentation[&id];
        let local = Point::new(point.x - presented.origin.x, point.y - presented.origin.y);
        if node.clip && !Rect::new(0.0, 0.0, bounds.size.width, bounds.size.height).contains(local)
        {
            return None;
        }
        if node.widget.hit_test_foreground(
            local,
            PaintContext {
                id,
                size: bounds.size,
                content_bounds: content_bounds(node, bounds),
            },
        ) {
            return Some(Hit { id, local });
        }
        if presented
            .children
            .clip
            .is_none_or(|clip| clip.contains(local))
        {
            for &child in node.children.iter().rev() {
                if let Some(hit) = self.hit_node(child, point, presentation) {
                    return Some(hit);
                }
            }
        }
        node.widget
            .hit_test(local, bounds.size)
            .then_some(Hit { id, local })
    }
}
