//! Lower embedded bitmap glyphs to portable images before backend submission.
//! Both backends use the same decoding, strike selection and placement. In
//! particular, Vello GPU must never receive its unsupported Pixmap paint path.
use super::kurbo::Affine;
use crate::{GlyphErrorPolicy, GlyphIssue, GlyphIssueKind, GlyphPreparationStats};
use skrifa::{
    GlyphId, MetadataProvider,
    bitmap::{BitmapData, BitmapFormat, Origin},
    instance::Size,
};
use std::collections::{BTreeMap, BTreeSet};
use zui_render::paint::{Command, FontId, GlyphRun, ImageResource, ImageSampling, Path, Scene};
use zui_render::renderer::{RenderError, RenderLimits};

type Key = (FontId, u32, u32, u32, u32);
#[derive(Default)]
pub struct ScenePreparer {
    images: BTreeMap<Key, ImageResource>,
    formats: BTreeMap<FontId, bool>,
    previous: Option<(Scene, u64, RenderLimits, PreparedScene)>,
    failures: BTreeMap<Key, GlyphIssueKind>,
    policy: GlyphErrorPolicy,
    stats: GlyphPreparationStats,
    max_bitmap_dimension: Option<u32>,
}
/// Validated backend-ready commands. Damage planning and replay must use this
/// same snapshot, never the source scene's command indices.
#[derive(Clone)]
pub struct PreparedScene(Scene);
impl PreparedScene {
    pub fn scene(&self) -> &Scene {
        &self.0
    }
}
impl ScenePreparer {
    #[cfg(feature = "gpu")]
    pub fn with_max_bitmap_dimension(maximum: u32) -> Self {
        Self {
            max_bitmap_dimension: Some(maximum),
            ..Default::default()
        }
    }

    pub fn set_glyph_error_policy(&mut self, policy: GlyphErrorPolicy) {
        if self.policy != policy {
            self.policy = policy;
            self.previous = None;
        }
    }
    // Bitmap selection and fallback budgets depend on all images in the frame.
    pub fn has_bitmap_fonts(&self) -> bool {
        self.formats.values().any(|value| *value)
    }
    pub fn stats(&self) -> &GlyphPreparationStats {
        &self.stats
    }
    pub fn prepare(
        &mut self,
        scene: &Scene,
        scale: f64,
        limits: RenderLimits,
    ) -> Result<PreparedScene, RenderError> {
        if let Some((old, old_scale, old_limits, lowered)) = &self.previous
            && *old_scale == scale.to_bits()
            && *old_limits == limits
            && old.same_commands(scene)
        {
            return Ok(lowered.clone());
        }
        scene.validate_at_scale(limits, scale)?;
        // Ordinary text keeps the original Arc-backed scene without cloning
        // glyph vectors. Parse each face's bitmap metadata at most once.
        let mut formats = BTreeMap::new();
        for command in scene.commands() {
            if let Command::Glyphs { run, .. } = command
                && !formats.contains_key(&run.font.id())
            {
                let bitmap = if let Some(value) = self.formats.get(&run.font.id()) {
                    *value
                } else {
                    skrifa::FontRef::from_index(run.font.bytes(), run.font.index())
                        .map_err(|_| RenderError::InvalidFont)?
                        .bitmap_strikes()
                        .format()
                        .is_some()
                };
                formats.insert(run.font.id(), bitmap);
            }
        }
        if !formats.values().any(|value| *value) {
            self.images.clear();
            self.failures.clear();
            self.stats = Default::default();
            self.formats = formats;
            let prepared = PreparedScene(scene.clone());
            self.previous = Some((scene.clone(), scale.to_bits(), limits, prepared.clone()));
            return Ok(prepared);
        }
        let mut images: BTreeMap<Key, ImageResource> = BTreeMap::new();
        let mut bytes = 0usize;
        let mut failures = BTreeMap::new();
        let mut report = GlyphPreparationStats::default();
        // Explicit image commands reserve their share before glyph decoding.
        // Fonts cannot accidentally consume resources needed by other content.
        let mut reserved = BTreeSet::new();
        let mut reserved_bytes = 0usize;
        for command in scene.commands() {
            if let Command::Image { image, .. } = command
                && reserved.insert(image.id())
            {
                reserved_bytes = reserved_bytes.saturating_add(image.bytes().len());
            }
        }
        let image_limit = limits.max_images.saturating_sub(reserved.len());
        let byte_limit = limits.max_image_bytes.saturating_sub(reserved_bytes);
        let mut commands = Vec::new();
        let mut changed = false;
        for command in scene.commands() {
            let Command::Glyphs {
                run,
                color,
                transform,
            } = command
            else {
                commands.push(command.clone());
                continue;
            };
            let font = skrifa::FontRef::from_index(run.font.bytes(), run.font.index())
                .map_err(|_| RenderError::InvalidFont)?;
            let strikes = font.bitmap_strikes();
            if strikes.format().is_none() {
                commands.push(command.clone());
                continue;
            }
            let apple = strikes.format() == Some(BitmapFormat::Sbix)
                && font
                    .localized_strings(skrifa::string::StringId::POSTSCRIPT_NAME)
                    .any(|name| name.chars().eq("AppleColorEmoji".chars()));
            let upem = font
                .metrics(Size::unscaled(), skrifa::instance::LocationRef::default())
                .units_per_em as f32;
            if upem == 0.0 {
                return Err(RenderError::InvalidFont);
            }
            let t = transform.0;
            let device_scale = scale * t[0].hypot(t[1]).max(t[2].hypot(t[3]));
            let mut outlines = Vec::new();
            for glyph in &run.glyphs {
                let id = GlyphId::new(glyph.id);
                let bitmap = if font.color_glyphs().get(id).is_some() {
                    None
                } else {
                    strikes.glyph_for_size(Size::new(run.font_size * device_scale as f32), id)
                };
                let Some(bitmap) = bitmap else {
                    outlines.push(*glyph);
                    continue;
                };
                changed = true;
                if !outlines.is_empty() {
                    commands.push(Command::Glyphs {
                        run: GlyphRun {
                            synthesis: run.synthesis,
                            glyphs: std::mem::take(&mut outlines),
                            font: run.font.clone(),
                            font_size: run.font_size,
                            normalized_coords: run.normalized_coords.clone(),
                        },
                        color: *color,
                        transform: *transform,
                    });
                }
                let tint = if matches!(bitmap.data, BitmapData::Mask(_)) {
                    u32::from_be_bytes([color.r, color.g, color.b, color.a])
                } else {
                    0
                };
                let key = (
                    run.font.id(),
                    glyph.id,
                    bitmap.ppem_x.to_bits(),
                    bitmap.ppem_y.to_bits(),
                    tint,
                );
                let image = if let Some(image) = images.get(&key) {
                    Ok(image.clone())
                } else if let Some(issue) = failures.get(&key).or_else(|| self.failures.get(&key)) {
                    Err(*issue)
                } else if images.len() >= image_limit {
                    Err(GlyphIssueKind::ImageBudget)
                } else {
                    let remaining = byte_limit.saturating_sub(bytes);
                    let result = if let Some(image) = self.images.get(&key) {
                        if image.bytes().len() <= remaining {
                            Ok(image.clone())
                        } else {
                            Err(GlyphIssueKind::ImageBudget)
                        }
                    } else {
                        super::glyph_bitmap::decode(
                            &bitmap,
                            *color,
                            remaining,
                            self.max_bitmap_dimension
                                .unwrap_or(zui_render::paint::ImageLimits::default().max_dimension),
                        )
                    };
                    if let Ok(image) = &result {
                        bytes += image.bytes().len();
                        images.insert(key, image.clone());
                    }
                    result
                };
                let image = match image {
                    Ok(image) => image,
                    Err(kind) => {
                        failures.insert(key, kind);
                        let issue = GlyphIssue {
                            font: run.font.id(),
                            glyph: glyph.id,
                            kind,
                        };
                        if self.policy == GlyphErrorPolicy::Strict {
                            return Err(match kind {
                                GlyphIssueKind::InvalidBitmap => RenderError::InvalidFont,
                                GlyphIssueKind::ImageBudget => RenderError::SceneTooComplex,
                            });
                        }
                        report.placeholder_glyphs += 1;
                        if report.issues.len() < 64 && !report.issues.contains(&issue) {
                            report.issues.push(issue);
                        }
                        // A font-independent marker cannot fail by loading a
                        // second font. Glyph positions/advances remain untouched.
                        let em = f64::from(run.font_size);
                        let advance = font
                            .glyph_metrics(
                                Size::new(run.font_size),
                                skrifa::instance::LocationRef::default(),
                            )
                            .advance_width(id)
                            .map(f64::from)
                            .unwrap_or(em * 0.6);
                        let width = if advance.is_finite() {
                            advance.max(em * 0.3)
                        } else {
                            em * 0.6
                        };
                        commands.push(Command::Stroke {
                            path: Path::rectangle(zui_render::types::Rect::new(
                                glyph.x as f64 + em * 0.05,
                                glyph.y as f64 - em * 0.8,
                                width * 0.8,
                                em * 0.7,
                            )),
                            brush: (*color).into(),
                            style: (em * 0.05).into(),
                            transform: *transform,
                        });
                        continue;
                    }
                };
                let font_scale = run.font_size / upem;
                let outer = if apple {
                    (0.0, f64::from(run.font_size) / 8.0)
                } else {
                    (
                        f64::from(bitmap.bearing_x * font_scale),
                        -f64::from(bitmap.bearing_y * font_scale),
                    )
                };
                let bottom = match bitmap.placement_origin {
                    Origin::TopLeft => 0.0,
                    Origin::BottomLeft => -f64::from(image.extent().height),
                };
                // Keep shaping's original logical position/advance. The bitmap
                // bearings and strike pixels only affect the painted image.
                let placed = Affine::new(t)
                    * Affine::translate((glyph.x as f64, glyph.y as f64))
                    * super::glyph_transform(run)
                    * Affine::translate(outer)
                    * Affine::scale_non_uniform(
                        f64::from(run.font_size / bitmap.ppem_x),
                        f64::from(run.font_size / bitmap.ppem_y),
                    )
                    * Affine::translate((
                        f64::from(bitmap.inner_bearing_x),
                        -f64::from(bitmap.inner_bearing_y) + bottom,
                    ));
                commands.push(Command::Image {
                    image,
                    sampling: ImageSampling::Bilinear,
                    transform: zui_render::types::Affine(placed.as_coeffs()),
                });
            }
            if !outlines.is_empty() {
                commands.push(Command::Glyphs {
                    run: GlyphRun {
                        synthesis: run.synthesis,
                        glyphs: outlines,
                        font: run.font.clone(),
                        font_size: run.font_size,
                        normalized_coords: run.normalized_coords.clone(),
                    },
                    color: *color,
                    transform: *transform,
                });
            }
        }
        let lowered = if changed {
            let result = Scene::from_commands(commands);
            result.validate_at_scale(limits, scale)?;
            result
        } else {
            scene.clone()
        };
        report.bitmap_bytes = bytes;
        report.bitmap_count = images.len();
        self.stats = report;
        // Invalid bytes are immutable; budget failures must be retried when the
        // scene changes and releases other resources. Identical scenes reuse
        // their prepared snapshot, including markers, without repeated decoding.
        failures.retain(|_, kind| *kind == GlyphIssueKind::InvalidBitmap);
        self.failures = failures;
        self.images = images;
        self.formats = formats;
        let prepared = PreparedScene(lowered);
        self.previous = Some((scene.clone(), scale.to_bits(), limits, prepared.clone()));
        Ok(prepared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zui_render::paint::{Filter, Layer};

    #[test]
    fn cached_scene_respects_new_scale_and_limits() {
        let mut preparer = ScenePreparer::default();
        let mut scene = Scene::new();
        scene.painter().with_layer(
            Layer {
                filter: Filter::GaussianBlur { sigma: 2. },
                ..Default::default()
            },
            |_| {},
        );
        let limits = RenderLimits {
            max_filter_extent: 6,
            ..Default::default()
        };
        preparer.prepare(&scene, 1., limits).unwrap();
        for (scale, budget) in [
            (2., limits),
            (
                1.,
                RenderLimits {
                    max_commands: 1,
                    ..limits
                },
            ),
        ] {
            assert!(matches!(
                preparer.prepare(&scene, scale, budget),
                Err(RenderError::SceneTooComplex)
            ));
        }
        preparer.prepare(&scene, 1., limits).unwrap();
    }
}
