use crate::paint::RenderError;
use alloc::{
    sync::{Arc, Weak},
    vec::Vec,
};
use core::{
    fmt,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_FONT_ID: AtomicUsize = AtomicUsize::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontId(usize);

fn next_id() -> Result<FontId, RenderError> {
    NEXT_FONT_ID
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map(FontId)
        .map_err(|_| RenderError::InvalidFont)
}

struct SourceData {
    id: FontId,
    bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
    budget_bytes: usize,
}

/// Shared immutable font file or collection, independent of a particular face.
#[derive(Clone)]
pub struct FontSource(Arc<SourceData>);
/// Weak ownership of a font source for cache accounting without pinning it.
pub struct WeakFontSource(Weak<SourceData>);
impl WeakFontSource {
    pub fn upgrade(&self) -> Option<FontSource> {
        self.0.upgrade().map(FontSource)
    }
    pub fn strong_count(&self) -> usize {
        self.0.strong_count()
    }
}
impl FontSource {
    pub fn downgrade(&self) -> WeakFontSource {
        WeakFontSource(Arc::downgrade(&self.0))
    }
    pub fn new(bytes: Arc<[u8]>) -> Result<Self, RenderError> {
        let len = bytes.len();
        Self::create(Arc::new(bytes), len)
    }

    /// Borrow a trusted, externally managed source (for example an OS font blob).
    /// No font bytes are copied. The owner must expose immutable bytes for its
    /// lifetime. External source memory is not charged to embedded-font budgets;
    /// this is not a process memory limit or an API for untrusted font uploads.
    pub fn external(bytes: Arc<dyn AsRef<[u8]> + Send + Sync>) -> Result<Self, RenderError> {
        Self::create(bytes, 0)
    }

    fn create(
        bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
        budget_bytes: usize,
    ) -> Result<Self, RenderError> {
        if bytes.as_ref().as_ref().is_empty() {
            return Err(RenderError::InvalidFont);
        }
        Ok(Self(Arc::new(SourceData {
            id: next_id()?,
            bytes,
            budget_bytes,
        })))
    }
    pub fn id(&self) -> FontId {
        self.0.id
    }
    pub fn bytes(&self) -> &[u8] {
        self.0.bytes.as_ref().as_ref()
    }
    /// Bytes charged to the embedded-font resource budget, not resident memory.
    pub fn budget_bytes(&self) -> usize {
        self.0.budget_bytes
    }
}

struct FontData {
    id: FontId,
    source: FontSource,
    index: u32,
}

/// A face in a shared font source. Scenes own its lifetime independently of the
/// text service; dropping an adapter never invalidates an existing scene.
#[derive(Clone)]
pub struct FontResource(Arc<FontData>);

/// Non-owning lookup entry for lazily discovered font faces.
pub struct WeakFontResource(Weak<FontData>);
impl WeakFontResource {
    pub fn upgrade(&self) -> Option<FontResource> {
        self.0.upgrade().map(FontResource)
    }
}
impl FontResource {
    /// Format/face validity is checked by the text service or rendering backend.
    pub fn new(bytes: Arc<[u8]>, index: u32) -> Result<Self, RenderError> {
        Self::from_source(FontSource::new(bytes)?, index)
    }
    pub fn from_source(source: FontSource, index: u32) -> Result<Self, RenderError> {
        Ok(Self(Arc::new(FontData {
            id: next_id()?,
            source,
            index,
        })))
    }
    pub fn downgrade(&self) -> WeakFontResource {
        WeakFontResource(Arc::downgrade(&self.0))
    }
    pub fn source(&self) -> &FontSource {
        &self.0.source
    }
    pub fn id(&self) -> FontId {
        self.0.id
    }
    pub fn index(&self) -> u32 {
        self.0.index
    }
    pub fn bytes(&self) -> &[u8] {
        self.0.source.bytes()
    }
}
impl AsRef<[u8]> for FontResource {
    fn as_ref(&self) -> &[u8] {
        self.bytes()
    }
}
impl PartialEq for FontResource {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}
impl Eq for FontResource {}
impl fmt::Debug for FontResource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FontResource")
            .field("id", &self.id())
            .field("index", &self.index())
            .field("byte_len", &self.bytes().len())
            .finish()
    }
}

/// Positioned glyph in logical coordinates; y is its baseline, increasing downwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

/// Synthetic outline styling, expressed in portable logical units.
/// Skew is the horizontal shear coefficient in Y-down screen coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FontSynthesis {
    pub skew: f32,
    /// Symmetric outline expansion in logical pixels; color/bitmap glyphs retain weight.
    pub embolden: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlyphRun {
    pub synthesis: FontSynthesis,
    pub font: FontResource,
    pub font_size: f32,
    pub glyphs: Vec<Glyph>,
    /// OpenType normalized variation coordinates, signed 2.14 fixed point.
    pub normalized_coords: Vec<i16>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::{RenderLimits, Scene};
    use crate::types::Color;

    #[test]
    fn collection_faces_share_storage_and_budget_but_have_distinct_ids() {
        let bytes: Arc<[u8]> = Arc::from(&b"shared collection"[..]);
        let source = FontSource::new(bytes.clone()).unwrap();
        let a = FontResource::from_source(source.clone(), 0).unwrap();
        let b = FontResource::from_source(source, 1).unwrap();
        assert_ne!(a.id(), b.id());
        assert_eq!(a.source().id(), b.source().id());
        assert_eq!(a.bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(b.bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(b.index(), 1);
        let weak = a.downgrade();
        let mut scene = Scene::new();
        for font in [a, b] {
            scene.painter().glyphs(
                GlyphRun {
                    synthesis: Default::default(),
                    font,
                    font_size: 12.0,
                    glyphs: Vec::new(),
                    normalized_coords: Vec::new(),
                },
                Color::WHITE,
            );
        }
        let limits = RenderLimits {
            max_font_bytes: bytes.len(),
            ..Default::default()
        };
        scene.validate(limits).unwrap();
        assert!(
            scene
                .validate(RenderLimits {
                    max_font_bytes: bytes.len() - 1,
                    ..limits
                })
                .is_err()
        );
        assert!(weak.upgrade().is_some());
        drop(scene);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn external_source_is_shared_and_explicitly_outside_embedded_budget() {
        let bytes: Arc<[u8]> = Arc::from(&b"external source"[..]);
        let source = FontSource::external(Arc::new(bytes.clone())).unwrap();
        assert_eq!(source.bytes().as_ptr(), bytes.as_ptr());
        assert_eq!(source.budget_bytes(), 0);
        assert_eq!(source.bytes().len(), bytes.len());
    }
}

/// Handling of a valid font's individual bitmap resources. Structural scene
/// errors and backend/device failures are never suppressed by this policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlyphErrorPolicy {
    /// Draw a geometric missing-glyph marker without altering layout or text.
    #[default]
    Placeholder,
    Strict,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphIssueKind {
    InvalidBitmap,
    ImageBudget,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphIssue {
    pub font: FontId,
    pub glyph: u32,
    pub kind: GlyphIssueKind,
}
/// Snapshot of the last successfully prepared scene; not cumulative logging.
/// Issues are unique and capped at 64; placeholder_glyphs includes all instances.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlyphPreparationStats {
    pub bitmap_bytes: usize,
    pub bitmap_count: usize,
    pub placeholder_glyphs: usize,
    pub issues: Vec<GlyphIssue>,
}
