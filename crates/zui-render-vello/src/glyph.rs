use zui_render::paint::FontId;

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
