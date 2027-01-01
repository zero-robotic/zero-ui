//! Read-only application access to nodes and their committed geometry.
use zui_core::api::{layout::LayoutBox, view::Key};
use zui_core::tree::{Tree, TreeError};
use zui_render::types::{NodeId, Rect};

/// The mounted view as seen by application callbacks.
#[derive(Clone, Copy)]
pub struct ViewContext<'a> {
    pub(crate) tree: &'a Tree,
}

/// Adapt a tree owned by a lower-level integration to an application callback.
pub fn view_context(tree: &Tree) -> ViewContext<'_> {
    ViewContext { tree }
}

impl<'a> ViewContext<'a> {
    pub fn root(&self) -> NodeId {
        self.tree.root()
    }

    pub fn children(&self, id: NodeId) -> Result<&'a [NodeId], TreeError> {
        self.tree.children(id)
    }

    pub fn parent(&self, id: NodeId) -> Result<Option<NodeId>, TreeError> {
        self.tree.parent(id)
    }

    pub fn key(&self, id: NodeId) -> Result<Option<&'a Key>, TreeError> {
        self.tree.key(id)
    }

    pub fn focused(&self) -> Option<NodeId> {
        self.tree.focused()
    }

    pub fn layout_box(&self, id: NodeId) -> Result<LayoutBox, TreeError> {
        self.tree.layout_box(id)
    }

    pub fn presented_bounds(&self, id: NodeId) -> Result<Rect, TreeError> {
        self.tree.presented_bounds(id)
    }
}
