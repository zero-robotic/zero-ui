//! Persistent widget ownership, independent of concrete layouts and backends.
mod animation;
mod children;
mod event;
mod focus;
mod geometry;
mod presentation;
mod retained;
pub use retained::PaintCacheStats;
mod reveal;
pub use event::{DispatchResult, TextInputTarget};
mod node;
mod reconcile;

pub use geometry::Hit;
pub use node::{Tree, TreeError, TreeLimits};
pub use reconcile::ReconcileReport;
