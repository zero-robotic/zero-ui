use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

use cosmic_text::{
    Attrs, Buffer as TextBuffer, FontSystem, Metrics as CosmicMetrics, Shaping, SwashCache, Wrap,
};
use zui_core::{Dip, PhysicalSize, Point, Rect, ScaleFactor};

use crate::{ClipShape, CustomLayerId, PaintCommand, RenderError};

static TEXT_MEASURE_CACHE: OnceLock<Mutex<TextMeasureCache>> = OnceLock::new();
static TEXT_SYSTEM: OnceLock<Mutex<TextSystem>> = OnceLock::new();

#[doc(hidden)]
pub struct TextSystem {
    pub fonts: FontSystem,
    pub rasterizer: SwashCache,
}

impl Default for TextSystem {
    fn default() -> Self {
        Self {
            fonts: FontSystem::new(),
            rasterizer: SwashCache::new(),
        }
    }
}

/// Bounded LRU for CPU text metrics. Text input and log-style views can
/// produce unbounded distinct strings, so this cache must not grow with the
/// lifetime of the process.
struct TextMeasureCache {
    measurements: HashMap<(String, u32), TextMeasurement>,
    last_used: HashMap<(String, u32), u64>,
    clock: u64,
    capacity: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TextMeasurement {
    width: Dip,
    ink_top: Dip,
    ink_bottom: Dip,
}

impl Default for TextMeasureCache {
    fn default() -> Self {
        Self {
            measurements: HashMap::new(),
            last_used: HashMap::new(),
            clock: 0,
            capacity: 4096,
        }
    }
}

impl TextMeasureCache {
    fn get(&mut self, key: &(String, u32)) -> Option<TextMeasurement> {
        let measurement = self.measurements.get(key).copied()?;
        self.touch(key);
        Some(measurement)
    }

    fn insert(&mut self, key: (String, u32), measurement: TextMeasurement) {
        self.measurements.insert(key.clone(), measurement);
        self.touch(&key);
        while self.measurements.len() > self.capacity {
            let Some(oldest) = self
                .last_used
                .iter()
                .min_by_key(|(_, stamp)| *stamp)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.measurements.remove(&oldest);
            self.last_used.remove(&oldest);
        }
    }

    fn touch(&mut self, key: &(String, u32)) {
        self.clock = self.clock.wrapping_add(1);
        self.last_used.insert(key.clone(), self.clock);
    }
}

/// Vertical metrics shared by text measurement and glyph rasterization.
/// All values are logical DIPs and use positive distances.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextMetrics {
    pub ascent: Dip,
    pub descent: Dip,
    pub line_gap: Dip,
    pub line_height: Dip,
}

/// Measured visible bounds of one text run, expressed relative to its
/// baseline. `ink_top` is normally negative and `ink_bottom` positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextRunMetrics {
    pub line: TextMetrics,
    pub ink_top: Dip,
    pub ink_bottom: Dip,
}

impl TextRunMetrics {
    pub fn ink_height(self) -> Dip {
        Dip((self.ink_bottom.0 - self.ink_top.0).max(0.0))
    }
}

/// Converts the toolkit's scale token to the point size passed to the font
/// rasterizer. Keeping this conversion here prevents widget-side constants
/// from drifting away from the renderer.
pub fn text_font_size(scale: u32) -> f32 {
    (scale.max(1) * 7) as f32
}

/// Returns the toolkit's logical line-box metrics. Actual ink bounds are
/// obtained from the same shaped glyph run used by [`PaintCommand::Text`].
pub fn text_metrics(scale: u32) -> TextMetrics {
    let font_size = text_font_size(scale);
    let line_height = font_size * 1.2;
    let ascent = font_size * 0.8;
    let descent = font_size * 0.2;
    let line_gap = (line_height - ascent - descent).max(0.0);
    TextMetrics {
        ascent: Dip(ascent),
        descent: Dip(descent),
        line_gap: Dip(line_gap),
        line_height: Dip(line_height),
    }
}

/// Returns both line-box metrics and the actual visible glyph envelope for a
/// run. Layout code uses this to derive a baseline from a desired visual
/// (ink) position, while the renderer only consumes that baseline.
pub fn text_run_metrics(text: &str, scale: u32) -> TextRunMetrics {
    let line = text_metrics(scale);
    let measurement = text_measurement(text, scale);
    TextRunMetrics {
        line,
        ink_top: measurement.ink_top,
        ink_bottom: measurement.ink_bottom,
    }
}

/// Measures text using the same system font used by the renderer.
pub fn measure_text(text: &str, scale: u32) -> Dip {
    text_measurement(text, scale).width
}

fn text_measurement(text: &str, scale: u32) -> TextMeasurement {
    let scale = scale.max(1);
    let key = (text.to_owned(), scale);
    let cache = TEXT_MEASURE_CACHE.get_or_init(|| Mutex::new(TextMeasureCache::default()));
    if let Some(measurement) = cache.lock().expect("text measure cache poisoned").get(&key) {
        return measurement;
    }
    let line = text_metrics(scale);
    let (width, ink) = shape_text_metrics(text, text_font_size(scale));
    let (ink_top, ink_bottom) = ink.unwrap_or((-line.ascent.0, line.descent.0));
    let measurement = TextMeasurement {
        width: Dip(width),
        ink_top: Dip(ink_top),
        ink_bottom: Dip(ink_bottom),
    };
    cache
        .lock()
        .expect("text measure cache poisoned")
        .insert(key, measurement);
    measurement
}

#[cfg(test)]
mod text_measure_cache_tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used_entry() {
        let mut cache = TextMeasureCache {
            capacity: 2,
            ..TextMeasureCache::default()
        };
        let measurement = |width| TextMeasurement {
            width: Dip(width),
            ink_top: Dip(-8.0),
            ink_bottom: Dip(2.0),
        };
        cache.insert(("first".into(), 1), measurement(10.0));
        cache.insert(("second".into(), 1), measurement(20.0));
        assert_eq!(cache.get(&("first".into(), 1)), Some(measurement(10.0)));
        cache.insert(("third".into(), 1), measurement(30.0));

        assert!(cache.get(&("second".into(), 1)).is_none());
        assert_eq!(cache.get(&("first".into(), 1)), Some(measurement(10.0)));
        assert_eq!(cache.get(&("third".into(), 1)), Some(measurement(30.0)));
    }

    #[test]
    fn custom_layer_lookup_walks_retained_children() {
        let mut root = RenderNode::default();
        let mut child = RenderNode::default();
        child.commands_mut().push(PaintCommand::CustomLayer {
            rect: Rect::default(),
            layer: CustomLayerId(19),
            opacity: 1.0,
        });
        root.add_child(child);

        assert_eq!(root.first_custom_layer(), Some(CustomLayerId(19)));
    }
}

#[doc(hidden)]
pub fn text_system() -> &'static Mutex<TextSystem> {
    TEXT_SYSTEM.get_or_init(|| Mutex::new(TextSystem::default()))
}

#[doc(hidden)]
pub fn text_buffer_for_backend(fonts: &mut FontSystem, text: &str, font_size: f32) -> TextBuffer {
    let metrics = CosmicMetrics::new(font_size, font_size * 1.2);
    let mut buffer = TextBuffer::new(fonts, metrics);
    buffer.set_wrap(fonts, Wrap::None);
    buffer.set_size(fonts, None, None);
    buffer.set_text(fonts, text, &Attrs::new(), Shaping::Advanced);
    buffer.shape_until_scroll(fonts, false);
    buffer
}

/// Runs backend text work under the shared font-system lock. Keeping the
/// callback in the SPI prevents a concrete renderer from owning a divergent
/// font database while the UI measures with this crate.
#[doc(hidden)]
pub fn with_text_system<R>(callback: impl FnOnce(&mut TextSystem) -> R) -> R {
    let mut system = text_system().lock().expect("text system poisoned");
    callback(&mut system)
}

/// Shapes and rasterizes at one logical pixel per DIP. This is used only for
/// layout and ink bounds; frame rendering rasterizes again at the surface's
/// final physical pixel density.
fn shape_text_metrics(text: &str, font_size: f32) -> (f32, Option<(f32, f32)>) {
    let mut system = text_system().lock().expect("text system poisoned");
    let TextSystem { fonts, rasterizer } = &mut *system;
    let buffer = text_buffer_for_backend(fonts, text, font_size);
    let mut width = 0.0_f32;
    let mut ink: Option<(f32, f32)> = None;
    for run in buffer.layout_runs() {
        width = width.max(run.line_w);
        for glyph in run.glyphs {
            let physical = glyph.physical((0.0, 0.0), 1.0);
            let Some(image) = rasterizer.get_image_uncached(fonts, physical.cache_key) else {
                continue;
            };
            if image.placement.width == 0 || image.placement.height == 0 {
                continue;
            }
            let top = physical.y as f32 - image.placement.top as f32;
            let bottom = top + image.placement.height as f32;
            ink = Some(match ink {
                Some((old_top, old_bottom)) => (old_top.min(top), old_bottom.max(bottom)),
                None => (top, bottom),
            });
        }
    }
    (width, ink)
}

// Paint commands and vector path types live in `paint.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageResource {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

impl ImageResource {
    pub fn new(width: u32, height: u32, rgba8: Vec<u8>) -> Result<Self, RenderError> {
        let expected = width as usize * height as usize * 4;
        if width == 0 || height == 0 || rgba8.len() != expected {
            return Err(RenderError::InvalidCommand(
                "image dimensions do not match RGBA8 data".into(),
            ));
        }
        Ok(Self {
            width,
            height,
            rgba8,
        })
    }
}

/// A temporary reason why an accepted scene was not presented to a native
/// surface. The renderer retains the submitted scene so a later redraw can
/// present it without requiring the UI to rebuild it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameDeferReason {
    Timeout,
    Occluded,
}

/// Result of submitting one coherent scene revision to a renderer.
///
/// `Deferred` is not a presented frame: it only confirms that the renderer
/// accepted and retained the scene. Callers must schedule another presentation
/// attempt and must not treat the window as visually up to date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameOutcome {
    Presented,
    Deferred(FrameDeferReason),
}

/// Authoritative lifecycle phase of one renderer-owned presentation surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfacePhase {
    #[default]
    Detached,
    Attached,
    Resized,
    Deferred(FrameDeferReason),
    Lost,
    Recovered,
    Presented,
}

/// Invalid surface lifecycle transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceTransitionError {
    pub from: SurfacePhase,
    pub to: SurfacePhase,
}

impl std::fmt::Display for SurfaceTransitionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "invalid surface lifecycle transition from {:?} to {:?}",
            self.from, self.to
        )
    }
}

impl std::error::Error for SurfaceTransitionError {}

/// Shared state machine used by native and headless renderer implementations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceLifecycle {
    phase: SurfacePhase,
}

impl SurfaceLifecycle {
    pub fn phase(self) -> SurfacePhase {
        self.phase
    }

    pub fn transition(&mut self, to: SurfacePhase) -> Result<(), SurfaceTransitionError> {
        let from = self.phase;
        let allowed = matches!(
            (from, to),
            (SurfacePhase::Detached, SurfacePhase::Attached)
                | (SurfacePhase::Attached, SurfacePhase::Resized)
                | (SurfacePhase::Attached, SurfacePhase::Presented)
                | (SurfacePhase::Attached, SurfacePhase::Deferred(_))
                | (SurfacePhase::Attached, SurfacePhase::Lost)
                | (SurfacePhase::Resized, SurfacePhase::Resized)
                | (SurfacePhase::Resized, SurfacePhase::Presented)
                | (SurfacePhase::Resized, SurfacePhase::Deferred(_))
                | (SurfacePhase::Resized, SurfacePhase::Lost)
                | (SurfacePhase::Deferred(_), SurfacePhase::Resized)
                | (SurfacePhase::Deferred(_), SurfacePhase::Presented)
                | (SurfacePhase::Deferred(_), SurfacePhase::Deferred(_))
                | (SurfacePhase::Deferred(_), SurfacePhase::Lost)
                | (SurfacePhase::Lost, SurfacePhase::Recovered)
                | (SurfacePhase::Recovered, SurfacePhase::Resized)
                | (SurfacePhase::Recovered, SurfacePhase::Presented)
                | (SurfacePhase::Recovered, SurfacePhase::Deferred(_))
                | (SurfacePhase::Recovered, SurfacePhase::Lost)
                | (SurfacePhase::Presented, SurfacePhase::Resized)
                | (SurfacePhase::Presented, SurfacePhase::Presented)
                | (SurfacePhase::Presented, SurfacePhase::Deferred(_))
                | (SurfacePhase::Presented, SurfacePhase::Lost)
                | (_, SurfacePhase::Detached)
        );
        if !allowed {
            return Err(SurfaceTransitionError { from, to });
        }
        self.phase = to;
        Ok(())
    }
}

/// Shared backend contract assertions. This module is feature-gated so the
/// winit and headless backend crates execute the exact same lifecycle suite
/// without adding test helpers to normal application builds.
#[cfg(feature = "test-support")]
pub mod test_support {
    use super::{FrameDeferReason, SurfaceLifecycle, SurfacePhase};

    pub fn assert_surface_lifecycle_contract() {
        let mut lifecycle = SurfaceLifecycle::default();
        assert_eq!(lifecycle.phase(), SurfacePhase::Detached);

        lifecycle.transition(SurfacePhase::Attached).unwrap();
        assert_eq!(lifecycle.phase(), SurfacePhase::Attached);

        lifecycle.transition(SurfacePhase::Resized).unwrap();
        assert_eq!(lifecycle.phase(), SurfacePhase::Resized);

        lifecycle
            .transition(SurfacePhase::Deferred(FrameDeferReason::Timeout))
            .unwrap();
        assert_eq!(
            lifecycle.phase(),
            SurfacePhase::Deferred(FrameDeferReason::Timeout)
        );

        lifecycle.transition(SurfacePhase::Lost).unwrap();
        assert_eq!(lifecycle.phase(), SurfacePhase::Lost);

        lifecycle.transition(SurfacePhase::Recovered).unwrap();
        assert_eq!(lifecycle.phase(), SurfacePhase::Recovered);

        lifecycle.transition(SurfacePhase::Presented).unwrap();
        assert_eq!(lifecycle.phase(), SurfacePhase::Presented);

        lifecycle.transition(SurfacePhase::Detached).unwrap();
        assert_eq!(lifecycle.phase(), SurfacePhase::Detached);
    }
}

/// Complete scale contract for a native rendering surface.
///
/// `device_scale_factor` is owned by the window system (for example Retina
/// 2x), while `ui_scale` is application content zoom. Keeping them separate
/// prevents a resize animation from being mistaken for a monitor-DPI change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceMetrics {
    pub physical_size: PhysicalSize,
    pub device_scale_factor: ScaleFactor,
    pub ui_scale: f32,
}

/// Grayscale glyph coverage tuning applied after physical-pixel
/// rasterization. `gamma` below one strengthens partially covered pixels;
/// `contrast` above one narrows the transition around half coverage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextRasterizationOptions {
    pub gamma: f32,
    pub contrast: f32,
}

impl Default for TextRasterizationOptions {
    fn default() -> Self {
        #[cfg(target_os = "linux")]
        {
            return Self {
                gamma: 0.82,
                contrast: 1.08,
            };
        }
        #[cfg(not(target_os = "linux"))]
        Self {
            gamma: 1.0,
            contrast: 1.0,
        }
    }
}

impl TextRasterizationOptions {
    #[doc(hidden)]
    pub fn normalized(self) -> Self {
        Self {
            gamma: if self.gamma.is_finite() && self.gamma > 0.0 {
                self.gamma.clamp(0.25, 4.0)
            } else {
                1.0
            },
            contrast: if self.contrast.is_finite() && self.contrast > 0.0 {
                self.contrast.clamp(0.25, 4.0)
            } else {
                1.0
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct RendererOptions {
    /// Coverage tuning for grayscale glyph atlases. Color glyphs and ordinary
    /// images always keep identity coverage.
    text_rasterization: TextRasterizationOptions,
}

impl RendererOptions {
    pub fn with_text_rasterization(mut self, gamma: f32, contrast: f32) -> Self {
        self.text_rasterization = TextRasterizationOptions { gamma, contrast }.normalized();
        self
    }

    pub fn text_rasterization(self) -> (f32, f32) {
        (
            self.text_rasterization.gamma,
            self.text_rasterization.contrast,
        )
    }
}

impl SurfaceMetrics {
    pub fn new(
        physical_size: PhysicalSize,
        device_scale_factor: ScaleFactor,
        ui_scale: f32,
    ) -> Self {
        Self {
            physical_size,
            device_scale_factor,
            ui_scale: if ui_scale.is_finite() && ui_scale > 0.0 {
                ui_scale
            } else {
                1.0
            },
        }
    }

    pub fn pixels_per_content_dip(self) -> ScaleFactor {
        ScaleFactor(self.device_scale_factor.0 * self.ui_scale as f64)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub matrix: [f32; 6],
}

impl Transform {
    pub const IDENTITY: Self = Self {
        matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };

    pub const fn identity() -> Self {
        Self::IDENTITY
    }

    pub const fn translate(x: Dip, y: Dip) -> Self {
        Self {
            matrix: [1.0, 0.0, 0.0, 1.0, x.0, y.0],
        }
    }

    pub const fn scale(x: f32, y: f32) -> Self {
        Self {
            matrix: [x, 0.0, 0.0, y, 0.0, 0.0],
        }
    }

    #[doc(hidden)]
    pub fn point(self, point: Point) -> Point {
        let [a, b, c, d, tx, ty] = self.matrix;
        Point {
            x: Dip(a * point.x.0 + c * point.y.0 + tx),
            y: Dip(b * point.x.0 + d * point.y.0 + ty),
        }
    }

    #[doc(hidden)]
    pub fn rect(self, rect: Rect) -> Rect {
        let corners = [
            rect.origin,
            Point {
                x: Dip(rect.origin.x.0 + rect.size.width.0),
                y: rect.origin.y,
            },
            Point {
                x: rect.origin.x,
                y: Dip(rect.origin.y.0 + rect.size.height.0),
            },
            Point {
                x: Dip(rect.origin.x.0 + rect.size.width.0),
                y: Dip(rect.origin.y.0 + rect.size.height.0),
            },
        ];
        let transformed = corners.map(|corner| self.point(corner));
        let left = transformed
            .iter()
            .map(|point| point.x.0)
            .fold(f32::INFINITY, f32::min);
        let top = transformed
            .iter()
            .map(|point| point.y.0)
            .fold(f32::INFINITY, f32::min);
        let right = transformed
            .iter()
            .map(|point| point.x.0)
            .fold(f32::NEG_INFINITY, f32::max);
        let bottom = transformed
            .iter()
            .map(|point| point.y.0)
            .fold(f32::NEG_INFINITY, f32::max);
        Rect {
            origin: Point {
                x: Dip(left),
                y: Dip(top),
            },
            size: zui_core::Size {
                width: Dip(right - left),
                height: Dip(bottom - top),
            },
        }
    }

    fn inverse(self) -> Option<Self> {
        let [a, b, c, d, tx, ty] = self.matrix;
        let determinant = a * d - b * c;
        (determinant.abs() > f32::EPSILON).then(|| Self {
            matrix: [
                d / determinant,
                -b / determinant,
                -c / determinant,
                a / determinant,
                (c * ty - d * tx) / determinant,
                (b * tx - a * ty) / determinant,
            ],
        })
    }

    /// Expresses this world-space transform in `parent_world` local space.
    /// Singular parents retain the original transform; they cannot define a
    /// meaningful local coordinate system.
    pub fn relative_to(self, parent_world: Self) -> Self {
        parent_world
            .inverse()
            .map(|inverse| compose_transform(inverse, self))
            .unwrap_or(self)
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirtyFlags(u8);

impl DirtyFlags {
    pub const LAYOUT: Self = Self(1 << 0);
    pub const PAINT: Self = Self(1 << 1);
    pub const CHILDREN: Self = Self(1 << 2);
    pub const RESOURCES: Self = Self(1 << 3);

    pub const fn empty() -> Self {
        Self(0)
    }
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// A small normalized set of invalidated rectangles. Overlapping rectangles
/// are coalesced, while distant regions remain independent so callers can
/// submit precise damage to the GPU.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DirtyRegionSet {
    regions: Vec<Rect>,
}

impl DirtyRegionSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, region: Rect) {
        let mut merged = region;
        let mut index = 0;
        while index < self.regions.len() {
            if rects_touch_or_overlap(self.regions[index], merged) {
                merged = union_rect(self.regions[index], merged);
                self.regions.remove(index);
            } else {
                index += 1;
            }
        }
        self.regions.push(merged);
    }

    pub fn extend(&mut self, regions: impl IntoIterator<Item = Rect>) {
        for region in regions {
            self.add(region);
        }
    }

    pub fn clear(&mut self) {
        self.regions.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.regions.is_empty()
    }

    pub fn as_slice(&self) -> &[Rect] {
        &self.regions
    }

    pub fn union(&self) -> Option<Rect> {
        self.regions.iter().copied().reduce(union_rect)
    }
}

/// Backend-neutral change set for a retained scene. UI frameworks map their
/// local widget identity to this stable numeric node identity before submit.
#[derive(Clone, Default)]
pub struct SceneUpdate {
    dirty_nodes: BTreeMap<RenderNodeId, DirtyRegionSet>,
    damage: DirtyRegionSet,
    full_rebuild: bool,
    /// Monotonically increasing version assigned by the UI scene owner.
    /// Zero denotes an unversioned submission for backwards-compatible
    /// renderer integrations.
    revision: u64,
}

impl SceneUpdate {
    pub fn invalidate_node(&mut self, node: RenderNodeId, region: Rect) {
        self.dirty_nodes.entry(node).or_default().add(region);
        self.damage.add(region);
    }
    pub fn request_full_rebuild(&mut self) {
        self.full_rebuild = true;
    }
    pub fn full_rebuild(&self) -> bool {
        self.full_rebuild
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn set_revision(&mut self, revision: u64) {
        self.revision = revision;
    }
    pub fn is_empty(&self) -> bool {
        !self.full_rebuild && self.dirty_nodes.is_empty() && self.damage.is_empty()
    }
    pub fn dirty_node_ids(&self) -> impl Iterator<Item = RenderNodeId> + '_ {
        self.dirty_nodes.keys().copied()
    }
    pub fn node_regions(&self) -> impl Iterator<Item = (RenderNodeId, &[Rect])> {
        self.dirty_nodes
            .iter()
            .map(|(id, regions)| (*id, regions.as_slice()))
    }
    pub fn damage_regions(&self) -> &[Rect] {
        self.damage.as_slice()
    }
    pub fn add_damage(&mut self, region: Rect) {
        self.damage.add(region);
    }
    pub fn extend_damage(&mut self, regions: impl IntoIterator<Item = Rect>) {
        self.damage.extend(regions);
    }
    pub fn merge(&mut self, mut update: Self) {
        self.full_rebuild |= update.full_rebuild;
        self.revision = self.revision.max(update.revision);
        self.damage.extend(
            std::mem::take(&mut update.damage)
                .as_slice()
                .iter()
                .copied(),
        );
        for (node, regions) in std::mem::take(&mut update.dirty_nodes) {
            self.dirty_nodes
                .entry(node)
                .or_default()
                .extend(regions.as_slice().iter().copied());
        }
    }
    pub fn clear(&mut self) {
        self.dirty_nodes.clear();
        self.damage.clear();
        self.full_rebuild = false;
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DirtyState {
    flags: DirtyFlags,
    regions: DirtyRegionSet,
}

impl DirtyState {
    pub(crate) fn flags(&self) -> DirtyFlags {
        self.flags
    }

    pub(crate) fn regions(&self) -> &DirtyRegionSet {
        &self.regions
    }

    pub(crate) fn is_dirty(&self) -> bool {
        !self.flags.is_empty() || !self.regions.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        self.flags = DirtyFlags::empty();
        self.regions.clear();
    }
}

/// Retained intermediate representation between widgets and the renderer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RenderNode {
    /// Bounds in the node's local coordinate system.
    pub(crate) local_bounds: Rect,
    /// Stable identity of the originating widget or retained scene node.
    pub(crate) id: Option<RenderNodeId>,
    pub(crate) transform: Transform,
    /// Node-owned clip scopes. They compose with inherited clips in order.
    pub(crate) clips: Vec<ClipShape>,
    pub(crate) opacity: f32,
    /// Copy-on-write command storage. A clean retained node shares its
    /// immutable command list with the previous tree.
    pub(crate) commands: Arc<Vec<PaintCommand>>,
    /// Copy-on-write child storage. Reusing a clean subtree is therefore an
    /// Arc clone; only the dirty path detaches its child vector.
    pub(crate) children: Arc<Vec<Self>>,
    pub(crate) dirty: DirtyState,
}

pub type RenderNodeId = u64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderNodeIndex {
    paths: HashMap<RenderNodeId, Vec<usize>>,
    ids_by_path: BTreeMap<Vec<usize>, RenderNodeId>,
}

impl RenderNodeIndex {
    pub fn path_for(&self, node_id: RenderNodeId) -> Option<&[usize]> {
        self.paths.get(&node_id).map(Vec::as_slice)
    }

    pub fn node<'a>(&self, root: &'a RenderNode, node_id: RenderNodeId) -> Option<&'a RenderNode> {
        let mut node = root;
        for index in self.path_for(node_id)? {
            node = node.children.get(*index)?;
        }
        Some(node)
    }

    /// Updates only changed subtrees after a retained-tree rebuild. Structural
    /// changes use an empty path (the root) and therefore intentionally
    /// rebuild the complete index.
    pub fn update_subtrees(&mut self, root: &RenderNode, paths: &[Vec<usize>]) {
        for prefix in paths {
            loop {
                let path = self
                    .ids_by_path
                    .range(prefix.clone()..)
                    .next()
                    .map(|(path, _)| path.clone());
                let Some(path) = path.filter(|path| path_starts_with(path, prefix)) else {
                    break;
                };
                if let Some(id) = self.ids_by_path.remove(&path) {
                    self.paths.remove(&id);
                }
            }
            let Some(node) = node_at_path(root, prefix) else {
                continue;
            };
            let mut path = prefix.clone();
            node.index_into(self, &mut path);
        }
    }
}

fn node_at_path<'a>(mut node: &'a RenderNode, path: &[usize]) -> Option<&'a RenderNode> {
    for index in path {
        node = node.children.get(*index)?;
    }
    Some(node)
}

impl RenderNode {
    pub fn new(bounds: Rect) -> Self {
        Self {
            local_bounds: bounds,
            id: None,
            transform: Transform::IDENTITY,
            clips: Vec::new(),
            opacity: 1.0,
            commands: Arc::new(Vec::new()),
            children: Arc::new(Vec::new()),
            dirty: DirtyState {
                flags: DirtyFlags::LAYOUT.union(DirtyFlags::PAINT),
                regions: DirtyRegionSet::new(),
            },
        }
    }

    pub fn for_widget(bounds: Rect) -> Self {
        let mut node = Self::new(Rect {
            origin: Point::default(),
            size: bounds.size,
        });
        node.transform = Transform::translate(bounds.origin.x, bounds.origin.y);
        node
    }

    pub fn local_bounds(&self) -> Rect {
        self.local_bounds
    }

    pub fn id(&self) -> Option<RenderNodeId> {
        self.id
    }

    pub fn transform(&self) -> Transform {
        self.transform
    }

    pub fn clips(&self) -> &[ClipShape] {
        &self.clips
    }

    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    pub fn commands(&self) -> &[PaintCommand] {
        &self.commands
    }

    pub fn children(&self) -> &[Self] {
        &self.children
    }

    pub fn dirty_flags(&self) -> DirtyFlags {
        self.dirty.flags()
    }

    pub fn dirty_regions(&self) -> &DirtyRegionSet {
        self.dirty.regions()
    }

    pub fn is_locally_dirty(&self) -> bool {
        self.dirty.is_dirty()
    }

    pub fn add_child(&mut self, child: Self) {
        Arc::make_mut(&mut self.children).push(child);
        self.mark_dirty(DirtyFlags::CHILDREN);
    }

    /// Returns the first custom layer referenced by this subtree. Concrete
    /// backends use this to reject unsupported native extensions explicitly
    /// instead of silently dropping application content.
    #[doc(hidden)]
    pub fn first_custom_layer(&self) -> Option<CustomLayerId> {
        self.commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::CustomLayer { layer, .. } => Some(*layer),
                _ => None,
            })
            .or_else(|| {
                self.children
                    .iter()
                    .find_map(RenderNode::first_custom_layer)
            })
    }

    pub fn build_index(&self) -> RenderNodeIndex {
        let mut index = RenderNodeIndex::default();
        let mut path = Vec::new();
        self.index_into(&mut index, &mut path);
        index
    }

    /// Reuses unchanged subtrees from a previous retained tree. Widgets do
    /// not participate in cache decisions; the tree builder supplies the
    /// current node and this method compares source ids to retain clean
    /// RenderNode subtrees.
    pub fn reuse_clean_subtrees(
        mut self,
        previous: Option<&Self>,
        dirty_paths: &[Vec<usize>],
        force_rebuild: bool,
    ) -> Self {
        let can_match = previous
            .map(|previous| previous.id == self.id)
            .unwrap_or(false);
        if can_match && !force_rebuild && dirty_paths.is_empty() {
            return previous.expect("previous node exists when matched").clone();
        }

        if let Some(previous) = previous.filter(|previous| previous.id == self.id) {
            let old_children = &previous.children;
            let children = std::mem::take(Arc::make_mut(&mut self.children));
            self.children = Arc::new(
                children
                    .into_iter()
                    .enumerate()
                    .map(|(index, child)| {
                        let child_paths = dirty_paths
                            .iter()
                            .filter(|path| path.first().copied() == Some(index))
                            .map(|path| path[1..].to_vec())
                            .collect::<Vec<_>>();
                        child.reuse_clean_subtrees(
                            old_children.get(index),
                            &child_paths,
                            force_rebuild,
                        )
                    })
                    .collect(),
            );
        }
        self
    }

    fn index_into(&self, index: &mut RenderNodeIndex, path: &mut Vec<usize>) {
        if let Some(id) = self.id {
            index.paths.insert(id, path.clone());
            index.ids_by_path.insert(path.clone(), id);
        }
        for (child_index, child) in self.children.iter().enumerate() {
            path.push(child_index);
            child.index_into(index, path);
            path.pop();
        }
    }

    pub fn child_mut(&mut self, index: usize) -> Option<&mut Self> {
        Arc::make_mut(&mut self.children).get_mut(index)
    }

    /// Mutates this node's local paint commands, detaching only this command
    /// vector when it is shared with a clean retained subtree.
    pub fn commands_mut(&mut self) -> &mut Vec<PaintCommand> {
        Arc::make_mut(&mut self.commands)
    }

    /// Marks a descendant as dirty and records the corresponding parent
    /// invalidation. This is the explicit propagation point for retained
    /// trees whose children are stored by value.
    pub fn mark_child_dirty(&mut self, index: usize, flags: DirtyFlags, region: Option<Rect>) {
        if let Some(child) = Arc::make_mut(&mut self.children).get_mut(index) {
            match region {
                Some(region) => child.mark_dirty_region(region),
                None => child.mark_dirty(flags),
            }
            self.mark_dirty(DirtyFlags::CHILDREN);
            if let Some(region) = region {
                self.mark_dirty_region(region);
            }
        }
    }

    /// Propagates an invalidation from a Widget path to the corresponding
    /// retained node and all of its ancestors. The path is relative to this
    /// node and follows child indices in the RenderNode tree.
    pub fn mark_dirty_path(&mut self, path: &[usize], flags: DirtyFlags, region: Option<Rect>) {
        if path.is_empty() {
            self.mark_dirty(flags);
            if let Some(region) = region {
                self.mark_dirty_region(region);
            }
            return;
        }

        self.mark_dirty(DirtyFlags::CHILDREN);
        if let Some(region) = region {
            self.mark_dirty_region(region);
        }
        if let Some(child) = Arc::make_mut(&mut self.children).get_mut(path[0]) {
            child.mark_dirty_path(&path[1..], flags, region);
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.is_dirty() || self.children.iter().any(Self::is_dirty)
    }

    pub fn accumulated_dirty_region(&self) -> Option<Rect> {
        let mut region = self.dirty.regions.union();
        for child in self.children.iter() {
            if let Some(child_region) = child.accumulated_dirty_region() {
                region = Some(match region {
                    Some(region) => union_rect(region, child_region),
                    None => child_region,
                });
            }
        }
        region
    }

    pub fn set_transform(&mut self, transform: Transform) {
        self.transform = transform;
        self.mark_dirty(DirtyFlags::PAINT);
    }

    pub fn set_id(&mut self, id: RenderNodeId) {
        self.id = Some(id);
    }

    /// Converts a world-space placement emitted by layout into a transform
    /// relative to `parent_world`. Rendering stores only the resulting local
    /// transform; this conversion is performed exactly once while building a
    /// node, never as a post-build tree walk.
    pub fn localize_to_parent(&mut self, parent_world: Transform) {
        self.transform = self.transform.relative_to(parent_world);
    }

    pub fn world_bounds(&self) -> Rect {
        self.transform.rect(self.local_bounds)
    }

    pub fn set_clip(&mut self, clip: Option<ClipShape>) {
        self.clips = clip.into_iter().collect();
        self.mark_dirty(DirtyFlags::PAINT);
    }

    pub fn push_clip(&mut self, clip: ClipShape) {
        self.clips.push(clip);
        self.mark_dirty(DirtyFlags::PAINT);
    }

    pub fn clear_clips(&mut self) {
        self.clips.clear();
        self.mark_dirty(DirtyFlags::PAINT);
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
        self.mark_dirty(DirtyFlags::PAINT);
    }

    pub fn mark_dirty(&mut self, flags: DirtyFlags) {
        self.dirty.flags = self.dirty.flags.union(flags);
    }

    pub fn mark_dirty_region(&mut self, region: Rect) {
        self.mark_dirty(DirtyFlags::PAINT);
        self.dirty.regions.add(region);
    }

    pub fn clear_dirty(&mut self) {
        self.dirty.clear();
        for child in Arc::make_mut(&mut self.children) {
            child.clear_dirty();
        }
    }
}

fn rects_touch_or_overlap(a: Rect, b: Rect) -> bool {
    let a_right = a.origin.x.0 + a.size.width.0;
    let a_bottom = a.origin.y.0 + a.size.height.0;
    let b_right = b.origin.x.0 + b.size.width.0;
    let b_bottom = b.origin.y.0 + b.size.height.0;
    a.origin.x.0 <= b_right
        && b.origin.x.0 <= a_right
        && a.origin.y.0 <= b_bottom
        && b.origin.y.0 <= a_bottom
}

fn path_starts_with(path: &[usize], prefix: &[usize]) -> bool {
    path.len() >= prefix.len() && path[..prefix.len()] == *prefix
}

fn compose_transform(parent: Transform, child: Transform) -> Transform {
    let [a, b, c, d, tx, ty] = parent.matrix;
    let [e, f, g, h, ux, uy] = child.matrix;
    Transform {
        matrix: [
            a * e + c * f,
            b * e + d * f,
            a * g + c * h,
            b * g + d * h,
            a * ux + c * uy + tx,
            b * ux + d * uy + ty,
        ],
    }
}

fn union_rect(a: Rect, b: Rect) -> Rect {
    let left = a.origin.x.0.min(b.origin.x.0);
    let top = a.origin.y.0.min(b.origin.y.0);
    let right = (a.origin.x.0 + a.size.width.0).max(b.origin.x.0 + b.size.width.0);
    let bottom = (a.origin.y.0 + a.size.height.0).max(b.origin.y.0 + b.size.height.0);
    Rect {
        origin: Point {
            x: Dip(left),
            y: Dip(top),
        },
        size: zui_core::Size {
            width: Dip(right - left),
            height: Dip(bottom - top),
        },
    }
}

pub struct RenderNodeBuilder {
    node: RenderNode,
}

impl RenderNodeBuilder {
    pub fn new(bounds: Rect) -> Self {
        Self {
            node: RenderNode::new(bounds),
        }
    }

    pub fn for_widget(bounds: Rect) -> Self {
        let mut builder = Self::new(Rect {
            origin: Point::default(),
            size: bounds.size,
        });
        builder.transform(Transform::translate(bounds.origin.x, bounds.origin.y));
        builder
    }

    pub fn commands_mut(&mut self) -> &mut Vec<PaintCommand> {
        Arc::make_mut(&mut self.node.commands)
    }

    pub fn add_child(&mut self, child: RenderNode) {
        self.node.add_child(child);
    }

    pub fn transform(&mut self, transform: Transform) -> &mut Self {
        self.node.transform = transform;
        self
    }

    pub fn id(&mut self, id: RenderNodeId) -> &mut Self {
        self.node.set_id(id);
        self
    }

    pub fn clip(&mut self, clip: Option<ClipShape>) -> &mut Self {
        self.node.clips = clip.into_iter().collect();
        self
    }

    pub fn opacity(&mut self, opacity: f32) -> &mut Self {
        self.node.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn finish(self) -> RenderNode {
        let mut node = self.node;
        node.clear_dirty();
        node
    }
}
