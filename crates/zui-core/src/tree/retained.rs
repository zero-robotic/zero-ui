//! Persistent local paint for retained targets. Layout and child order still
//! belong to Tree. Geometry changes refresh coverage without repainting clean widgets.
use super::{Tree, TreeError, geometry::content_bounds, node::Node, presentation::Presentation};
use crate::api::widget::{ChildViewport, Invalidation, PaintContext};
use alloc::{collections::BTreeMap, vec::Vec};
use zui_render::{
    paint::{Command, Filter, Painter, Path, RegionalBudget, Scene},
    renderer::{Coverage, DamageRect, Frame, FrameDamage},
    types::{Affine, NodeId, Rect},
};

struct RenderNode {
    bounds: Rect,
    children: Vec<NodeId>,
    subtree: Coverage,
    background: Scene,
    foreground: Scene,
    viewport: ChildViewport,
    clip: bool,
    coverage: Coverage,
    filtered: bool,
}

impl RenderNode {
    fn record(id: NodeId, node: &Node, positions: &Presentation, frame: Option<Frame>) -> Self {
        let bounds = node.layout.bounds;
        let context = PaintContext {
            id,
            size: bounds.size,
            content_bounds: content_bounds(node, bounds),
        };
        let mut background = Scene::new();
        let mut foreground = Scene::new();
        node.widget.paint(context, &mut background.painter());
        node.widget
            .paint_foreground(context, &mut foreground.painter());
        let position = &positions[&id];
        let filtered = background
            .commands()
            .iter()
            .chain(foreground.commands())
            .any(|cmd| matches!(cmd,Command::PushLayer{layer,..} if layer.filter!=Filter::None));
        let mut item = Self {
            bounds,
            children: node.children.clone(),
            subtree: Coverage::Unknown,
            background,
            foreground,
            viewport: position.children,
            clip: node.clip,
            coverage: Coverage::Unknown,
            filtered,
        };
        item.locate(id, positions, frame);
        item
    }
    fn locate(&mut self, id: NodeId, positions: &Presentation, frame: Option<Frame>) {
        let position = &positions[&id];
        self.viewport = position.children;
        let Some(frame) = frame else {
            return;
        };
        self.coverage = if self.clip {
            Coverage::clip(
                Rect {
                    origin: position.origin,
                    size: self.bounds.size,
                },
                frame,
            )
        } else {
            Coverage::ink(
                self.background
                    .commands()
                    .iter()
                    .chain(self.foreground.commands()),
                position.origin,
                frame,
            )
        };
    }
    fn bytes(&self) -> usize {
        self.background
            .storage_bytes()
            .saturating_add(self.foreground.storage_bytes())
            .saturating_add(size_of::<(NodeId, Self)>())
            .saturating_add(self.children.capacity() * size_of::<NodeId>())
    }
    fn compatible(&self, next: &Self, budget: &mut RegionalBudget) -> bool {
        self.viewport == next.viewport
            && self.clip == next.clip
            && budget.replace(&self.background, &next.background)
            && budget.replace(&self.foreground, &next.foreground)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaintCacheStats {
    pub reused_nodes: usize,
    pub painted_nodes: usize,
    pub retained_bytes: usize,
}

pub(crate) struct RenderTree {
    frame: Option<Frame>,
    nodes: BTreeMap<NodeId, RenderNode>,
    bytes: usize,
    filtered: usize,
    regional: RegionalBudget,
    snapshot: Option<Scene>,
    pub(super) geometry_changed: bool,
    pub(super) budget: usize,
    pub(super) stats: PaintCacheStats,
}
impl Default for RenderTree {
    fn default() -> Self {
        Self {
            frame: None,
            nodes: BTreeMap::new(),
            bytes: 0,
            filtered: 0,
            regional: Default::default(),
            snapshot: None,
            geometry_changed: true,
            budget: 16 * 1024 * 1024,
            stats: Default::default(),
        }
    }
}

impl Tree {
    /// Independent snapshots and window updates share the same render nodes.
    pub fn scene(&mut self) -> Result<Scene, TreeError> {
        self.compose(None, None).map(|(scene, _)| scene)
    }

    /// Supply the last successfully presented frame on this target, or None
    /// for a new, lost or skipped target. Submit the result in order.
    pub fn scene_update(
        &mut self,
        frame: Frame,
        previous: Option<Frame>,
    ) -> Result<(Scene, FrameDamage), TreeError> {
        self.compose(Some(frame), previous)
    }

    fn compose(
        &mut self,
        frame: Option<Frame>,
        previous: Option<Frame>,
    ) -> Result<(Scene, FrameDamage), TreeError> {
        if self.dirty == Invalidation::Layout {
            return Err(TreeError::LayoutRequired);
        }
        if self.dirty == Invalidation::None
            && self.render_tree.frame == frame
            && !self.render_tree.nodes.is_empty()
        {
            let render = &mut self.render_tree;
            render.stats.painted_nodes = 0;
            render.stats.reused_nodes = self.nodes.len();
            if frame.is_some() && previous == frame {
                return Ok((Scene::new(), FrameDamage::Regions(Vec::new())));
            }
            if let Some(scene) = &render.snapshot {
                return Ok((scene.clone(), FrameDamage::Full));
            }
        }
        let positions = self.presentation()?;
        let render = &mut self.render_tree;
        let mut dirty = core::mem::take(&mut self.paint_dirty);
        if render.nodes.is_empty() {
            dirty.extend(self.nodes.keys().copied());
        }
        let mut relocate = render.geometry_changed || frame != render.frame;
        let mut full = relocate
            || frame.is_none()
            || previous != frame
            || (render.filtered != 0 && !dirty.is_empty());
        let mut regions = Vec::new();
        let mut rebound = Vec::new();
        let painted = dirty.len();
        render.snapshot = None;
        for id in dirty {
            let mut next = RenderNode::record(id, &self.nodes[&id], &positions, frame);
            if let Some(old) = render.nodes.get(&id) {
                render.bytes -= old.bytes();
                render.filtered -= usize::from(old.filtered);
                relocate |= old.viewport != next.viewport;
                next.subtree = old.subtree;
                if !relocate && (old.coverage != next.coverage || old.clip != next.clip) {
                    rebound.push(id);
                }
                if !full {
                    full = !old.compatible(&next, &mut render.regional)
                        || !old.coverage.merge_into(&mut regions)
                        || !next.coverage.merge_into(&mut regions);
                }
            } else {
                relocate = true;
                full = true;
            }
            render.filtered += usize::from(next.filtered);
            render.bytes = render.bytes.saturating_add(next.bytes());
            render.nodes.insert(id, next);
        }
        if relocate {
            if painted != self.nodes.len() {
                for (&id, item) in &mut render.nodes {
                    item.locate(id, &positions, frame);
                }
            }
            render.rebound(self.root, true);
        } else {
            for id in rebound {
                let mut current = Some(id);
                while let Some(id) = current {
                    if !render.rebound(id, false) {
                        break;
                    }
                    current = self.nodes[&id].parent;
                }
            }
        }
        render.geometry_changed = false;
        render.frame = frame;
        full |= relocate || (render.filtered != 0 && painted != 0);
        if let Some(f) = frame {
            let pixels = regions.iter().map(|r| r.pixels()).sum::<u64>();
            full |= pixels > u64::from(f.extent.width) * u64::from(f.extent.height) / 5 * 3;
        }
        let mut scene = Scene::new();
        let mut retained_bytes = render.bytes;
        if full {
            render.regional = Default::default();
            render.emit(self.root, None, &mut scene.painter());
            let bytes = scene.storage_bytes();
            if bytes <= render.budget.saturating_sub(render.bytes) {
                render.snapshot = Some(scene.clone());
                retained_bytes += bytes;
            }
        } else if !regions.is_empty() {
            render.emit(self.root, Some(&regions), &mut scene.painter());
        }
        render.stats = PaintCacheStats {
            painted_nodes: painted,
            reused_nodes: self.nodes.len() - painted,
            retained_bytes,
        };
        if render.bytes > render.budget {
            render.clear();
        }
        self.dirty = Invalidation::None;
        Ok((
            scene,
            if full {
                FrameDamage::Full
            } else {
                FrameDamage::Regions(regions)
            },
        ))
    }
}

impl RenderTree {
    pub(super) fn clear(&mut self) {
        *self = Self {
            budget: self.budget,
            stats: PaintCacheStats {
                retained_bytes: 0,
                ..self.stats
            },
            ..Default::default()
        };
    }
    pub(super) fn remove(&mut self, id: NodeId) {
        if let Some(old) = self.nodes.remove(&id) {
            self.bytes -= old.bytes();
            self.filtered -= usize::from(old.filtered);
        }
        self.snapshot = None;
        self.geometry_changed = true;
    }
    // Rebuild bottom-up on layout. For paint edits, stop at the first
    // unchanged ancestor. Clipped parents bound all descendant overflow.
    fn rebound(&mut self, id: NodeId, recursive: bool) -> bool {
        let mut coverage = self.nodes[&id].coverage;
        let clipped = self.nodes[&id].clip;
        if recursive || !clipped {
            for i in 0..self.nodes[&id].children.len() {
                let child = self.nodes[&id].children[i];
                if recursive {
                    self.rebound(child, true);
                }
                if !clipped {
                    coverage = coverage.union(self.nodes[&child].subtree);
                }
            }
        }
        let item = self.nodes.get_mut(&id).unwrap();
        core::mem::replace(&mut item.subtree, coverage) != coverage
    }
    fn emit(&self, id: NodeId, regions: Option<&[DamageRect]>, p: &mut Painter<'_>) {
        let item = &self.nodes[&id];
        let visible = regions.is_none_or(|rs| item.coverage.intersects(rs));
        if regions.is_some_and(|rs| !item.subtree.intersects(rs)) {
            return;
        }
        let bounds = item.bounds;
        p.with_transform(Affine::translate(bounds.origin.x, bounds.origin.y), |p| {
            let paint = |p: &mut Painter<'_>| {
                if visible {
                    p.append(&item.background);
                }
                let draw_children = |p: &mut Painter<'_>| {
                    let offset = item.viewport.translation;
                    p.with_transform(Affine::translate(offset.x, offset.y), |p| {
                        for &child in &item.children {
                            self.emit(child, regions, p);
                        }
                    });
                };
                if let Some(clip) = item.viewport.clip {
                    p.with_clip(Path::rectangle(clip), draw_children);
                } else {
                    draw_children(p);
                }
                if visible {
                    p.append(&item.foreground);
                }
            };
            if item.clip {
                p.with_clip(
                    Path::rectangle(Rect::new(0., 0., bounds.size.width, bounds.size.height)),
                    paint,
                );
            } else {
                paint(p);
            }
        });
    }
}
