//! Internal lowering shared by the two Vello adapters, never by UI consumers.
//!
//! Keeping command interpretation here ensures identical transforms, fills,
//! clipping and background semantics without coupling one renderer to the other.
use vello_common::{
    filter_effects::{EdgeMode, Filter as VelloFilter, FilterPrimitive},
    paint::PaintType,
};
use vello_common::{
    kurbo::{Affine, BezPath, Stroke},
    peniko::Color,
};
use zui_render::paint::{
    BlendMode, Brush, FillRule, Filter, Layer, LineCap, LineJoin, StrokeStyle,
};
use zui_render::paint::{Command, Path, PathElement, Scene};
use zui_render::renderer::{Frame, RenderError, RenderLimits};
mod color_bounds;
pub mod damage;
mod glyph_bitmap;
mod prepare;
pub use prepare::{PreparedScene, ScenePreparer};

pub use glifo::{Glyph, NormalizedCoord};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[cfg(feature = "gpu")]
pub use vello_common::{TextureId, geometry, paint};
pub use vello_common::{kurbo, peniko};

/// Retains identities across frames, while dropping fonts absent from the current scene.
#[derive(Default)]
pub struct FontCache(BTreeMap<zui_render::paint::FontId, peniko::FontData>);
impl FontCache {
    pub(crate) fn prepare(&mut self, scene: &Scene, regional: bool) {
        if self.0.is_empty() {
            return;
        }
        // A patch omits off-region resources. Prune on a complete scene
        // or a cache miss so arbitrary new identities cannot grow the cache.
        if regional && scene.commands().iter().all(|cmd| !matches!(cmd, Command::Glyphs { run, .. } if !self.0.contains_key(&run.font.id()))) {
            return; }
        let used: BTreeSet<_> = scene
            .commands()
            .iter()
            .filter_map(|command| match command {
                Command::Glyphs { run, .. } => Some(run.font.id()),
                _ => None,
            })
            .collect();
        self.0.retain(|id, _| used.contains(id));
    }
    fn get(
        &mut self,
        font: &zui_render::paint::FontResource,
    ) -> Result<peniko::FontData, RenderError> {
        if let Some(data) = self.0.get(&font.id()) {
            return Ok(data.clone());
        }
        // Glifo assumes a valid sfnt/collection face and unwraps this parse.
        // Keep that precondition inside the adapter, not in callers/widgets.
        skrifa::FontRef::from_index(font.bytes(), font.index())
            .map_err(|_| RenderError::InvalidFont)?;
        let data = peniko::FontData::new(peniko::Blob::new(Arc::new(font.clone())), font.index());
        self.0.insert(font.id(), data.clone());
        Ok(data)
    }
}

pub fn glyphs(run: &zui_render::paint::GlyphRun) -> impl Iterator<Item = Glyph> + Clone + '_ {
    run.glyphs.iter().map(|glyph| Glyph {
        id: glyph.id,
        x: glyph.x,
        y: glyph.y,
    })
}
pub fn glyph_transform(run: &zui_render::paint::GlyphRun) -> Affine {
    Affine::new([1.0, 0.0, f64::from(run.synthesis.skew), 1.0, 0.0, 0.0])
}
pub fn font_embolden(run: &zui_render::paint::GlyphRun) -> glifo::FontEmbolden {
    let amount = f64::from(run.synthesis.embolden);
    glifo::FontEmbolden::new(kurbo::Diagonal2::new(amount, amount))
}
pub fn coords(run: &zui_render::paint::GlyphRun) -> &[NormalizedCoord] {
    &run.normalized_coords
}

pub trait Canvas {
    fn image(
        &mut self,
        image: &zui_render::paint::ImageResource,
        sampling: zui_render::paint::ImageSampling,
    ) -> Result<(), RenderError>;
    fn glyphs(
        &mut self,
        run: &zui_render::paint::GlyphRun,
        font: &peniko::FontData,
        color: Color,
    ) -> Result<(), RenderError>;
    fn transform(&mut self, transform: Affine);
    fn fill(&mut self, path: &BezPath, paint: PaintType, rule: peniko::Fill);
    fn push_layer(&mut self, blend: peniko::BlendMode, opacity: f32, filter: Option<VelloFilter>);
    fn pop_layer(&mut self);
    fn stroke(&mut self, path: &BezPath, paint: PaintType, stroke: Stroke);
    fn push_clip(&mut self, path: &BezPath);
    fn pop_clip(&mut self);
}

pub fn dimensions(frame: Frame, limits: RenderLimits) -> Result<(u16, u16), RenderError> {
    frame.validate(limits)?;
    let width = u16::try_from(frame.extent.width).map_err(|_| RenderError::TargetTooLarge)?;
    let height = u16::try_from(frame.extent.height).map_err(|_| RenderError::TargetTooLarge)?;
    Ok((width, height))
}

pub fn replay_filtered(
    scene: &Scene,
    frame: Frame,
    region: damage::DamageRect,
    fonts: &mut FontCache,
    canvas: &mut impl Canvas,
    plan: Option<&damage::DamagePlan>,
) -> Result<(), RenderError> {
    canvas.transform(Affine::IDENTITY);
    canvas.fill(
        &kurbo::Rect::new(0.0, 0.0, region.width as f64, region.height as f64).to_path(0.1),
        color(frame.background).into(),
        peniko::Fill::NonZero,
    );
    let scale =
        Affine::translate((-(region.x as f64), -(region.y as f64))) * Affine::scale(frame.scale);
    let mut replay = |commands: &[Command]| {
        for command in commands {
            match command {
                Command::Image {
                    image,
                    sampling,
                    transform,
                } => {
                    canvas.transform(scale * Affine::new(transform.0));
                    canvas.image(image, *sampling)?;
                }
                Command::Glyphs {
                    run,
                    color: paint,
                    transform,
                } => {
                    canvas.transform(scale * Affine::new(transform.0));
                    canvas.glyphs(run, &fonts.get(&run.font)?, color(*paint))?;
                }
                Command::Fill {
                    path,
                    brush,
                    rule,
                    transform,
                } => {
                    canvas.transform(scale * Affine::new(transform.0));
                    canvas.fill(
                        &lower_path(path),
                        lower_brush(brush),
                        match rule {
                            FillRule::NonZero => peniko::Fill::NonZero,
                            FillRule::EvenOdd => peniko::Fill::EvenOdd,
                        },
                    );
                }
                Command::Stroke {
                    path,
                    brush,
                    style,
                    transform,
                } => {
                    canvas.transform(scale * Affine::new(transform.0));
                    canvas.stroke(&lower_path(path), lower_brush(brush), lower_stroke(style));
                }
                Command::PushLayer { layer, transform } => {
                    canvas.transform(scale * Affine::new(transform.0));
                    push_layer(canvas, *layer);
                }
                Command::PopLayer => canvas.pop_layer(),
                Command::PushClip { path, transform } => {
                    canvas.transform(scale * Affine::new(transform.0));
                    canvas.push_clip(&lower_path(path));
                }
                Command::PopClip => canvas.pop_clip(),
            }
        }
        Ok(())
    };
    match plan {
        Some(plan) => plan.visit(scene, region, replay),
        None => replay(scene.commands()),
    }
}

fn color(value: zui_render::types::Color) -> Color {
    Color::from_rgba8(value.r, value.g, value.b, value.a)
}

fn lower_path(path: &Path) -> BezPath {
    let mut result = BezPath::new();
    for element in path.elements() {
        match *element {
            PathElement::MoveTo(p) => result.move_to((p.x, p.y)),
            PathElement::LineTo(p) => result.line_to((p.x, p.y)),
            PathElement::QuadTo(c, p) => result.quad_to((c.x, c.y), (p.x, p.y)),
            PathElement::CubicTo(a, b, p) => result.curve_to((a.x, a.y), (b.x, b.y), (p.x, p.y)),
            PathElement::Close => result.close_path(),
        }
    }
    result
}

use kurbo::Shape;

/// Sampling policy shared by CPU pixmaps and GPU external textures.
pub fn image_sampler(sampling: zui_render::paint::ImageSampling) -> peniko::ImageSampler {
    peniko::ImageSampler {
        quality: match sampling {
            zui_render::paint::ImageSampling::Nearest => peniko::ImageQuality::Low,
            zui_render::paint::ImageSampling::Bilinear => peniko::ImageQuality::Medium,
        },
        ..Default::default()
    }
}

fn lower_brush(brush: &Brush) -> PaintType {
    let (mut gradient, stops) = match brush {
        Brush::Solid(c) => return color(*c).into(),
        Brush::Linear { start, end, stops } => (
            peniko::Gradient::new_linear((start.x, start.y), (end.x, end.y)),
            stops,
        ),
        Brush::Radial {
            center,
            radius,
            stops,
        } => (
            peniko::Gradient::new_radial((center.x, center.y), *radius),
            stops,
        ),
    };
    for &(t, c) in stops.iter() {
        gradient.stops.push((t, color(c)).into());
    }
    PaintType::Gradient(gradient)
}
fn lower_stroke(style: &StrokeStyle) -> Stroke {
    let stroke = Stroke::new(style.width)
        .with_miter_limit(style.miter_limit.into())
        .with_caps(match style.cap {
            LineCap::Butt => kurbo::Cap::Butt,
            LineCap::Round => kurbo::Cap::Round,
            LineCap::Square => kurbo::Cap::Square,
        })
        .with_join(match style.join {
            LineJoin::Miter => kurbo::Join::Miter,
            LineJoin::Round => kurbo::Join::Round,
            LineJoin::Bevel => kurbo::Join::Bevel,
        });
    if let Some(dash) = &style.dash {
        stroke.with_dashes(
            dash.offset.into(),
            dash.intervals.iter().copied().map(f64::from),
        )
    } else {
        stroke
    }
}
fn push_layer(canvas: &mut impl Canvas, layer: Layer) {
    let mix = match layer.blend {
        BlendMode::Normal => peniko::Mix::Normal,
        BlendMode::Multiply => peniko::Mix::Multiply,
        BlendMode::Screen => peniko::Mix::Screen,
        BlendMode::Overlay => peniko::Mix::Overlay,
        BlendMode::Darken => peniko::Mix::Darken,
        BlendMode::Lighten => peniko::Mix::Lighten,
        BlendMode::Difference => peniko::Mix::Difference,
    };
    let filter = match layer.filter {
        Filter::None => None,
        Filter::GaussianBlur { sigma } => Some(FilterPrimitive::GaussianBlur {
            std_deviation: sigma,
            edge_mode: EdgeMode::None,
        }),
        Filter::DropShadow {
            dx,
            dy,
            sigma,
            color: c,
        } => Some(FilterPrimitive::DropShadow {
            dx,
            dy,
            std_deviation: sigma,
            color: color(c),
            edge_mode: EdgeMode::None,
        }),
    };
    canvas.push_layer(
        mix.into(),
        layer.opacity,
        filter.map(VelloFilter::from_primitive),
    );
}
