//! Replay portable drawing commands on raster and native GPU Skia canvases.
#![deny(unsafe_code)]
#[cfg(any(feature = "opengl", all(feature = "metal", target_os = "macos")))]
mod gpu;
#[cfg(all(feature = "metal", target_os = "macos"))]
#[allow(unsafe_code)]
mod metal;
#[cfg(all(feature = "metal", target_os = "macos"))]
pub use metal::Metal;
#[cfg(feature = "opengl")]
#[allow(unsafe_code)]
mod opengl;
#[cfg(feature = "opengl")]
pub use opengl::OpenGl;
mod outlines;
mod style;
use skia_safe as sk;
use std::collections::BTreeMap;
use zui_render::paint::{Command, FontId, GlyphRun, ImageSampling, Path, PathElement, Scene};
use zui_render::renderer::{Frame, OffscreenRenderer, PixelBuffer, RenderError, RenderLimits};
use zui_render::types::{Affine, Color, Extent, Point};

/// Shared scene renderer. Reuse between frames to retain typefaces.
pub struct SkiaRenderer {
    limits: RenderLimits,
    manager: sk::FontMgr,
    faces: BTreeMap<FontId, Option<sk::Typeface>>,
}

impl SkiaRenderer {
    pub fn new(limits: RenderLimits) -> Self {
        Self {
            limits,
            manager: sk::FontMgr::new(),
            faces: BTreeMap::new(),
        }
    }

    fn glyphs(
        &mut self,
        canvas: &sk::Canvas,
        run: &GlyphRun,
        color: Color,
    ) -> Result<(), RenderError> {
        let mut paint = paint(color);
        if run.synthesis.embolden > 0.0 {
            paint
                .set_style(sk::PaintStyle::StrokeAndFill)
                .set_stroke_width(2.0 * run.synthesis.embolden);
        }
        if run.normalized_coords.iter().any(|&axis| axis != 0) {
            return outlines::draw(canvas, run, &paint);
        }
        // Some system font managers reject nonzero faces in TTC data.
        // Cache that result too, so subsequent runs use the exact collection face.
        let index = run.font.index();
        if index > i32::MAX as u32 {
            return Err(RenderError::InvalidFont);
        }
        let face = self.faces.entry(run.font.id()).or_insert_with(|| {
            let data = sk::Data::new_with_owner(run.font.clone());
            self.manager.new_from_data(data, index)
        });
        let Some(face) = face else {
            return outlines::draw(canvas, run, &paint);
        };
        let mut font = sk::Font::new(face.clone(), run.font_size);
        font.set_subpixel(true).set_skew_x(run.synthesis.skew);
        let mut ids = Vec::with_capacity(run.glyphs.len());
        let mut positions = Vec::with_capacity(run.glyphs.len());
        for glyph in &run.glyphs {
            ids.push(u16::try_from(glyph.id).map_err(|_| RenderError::InvalidFont)?);
            positions.push(sk::Point::new(glyph.x, glyph.y));
        }
        canvas.draw_glyphs_at(&ids, positions.as_slice(), (0., 0.), &font, &paint);
        Ok(())
    }

    fn draw(
        &mut self,
        canvas: &sk::Canvas,
        scene: &Scene,
        frame: Frame,
    ) -> Result<(), RenderError> {
        canvas.clear(rgba(frame.background));
        let mut used = std::collections::BTreeSet::new();
        for cmd in scene.commands() {
            // Each command carries an absolute transform. Clips persist in device space.
            match cmd {
                Command::Fill {
                    path,
                    brush,
                    rule,
                    transform,
                } => {
                    set_transform(canvas, *transform, frame.scale)?;
                    let mut path = path_for(path);
                    if *rule == zui_render::paint::FillRule::EvenOdd {
                        path.set_fill_type(sk::PathFillType::EvenOdd);
                    }
                    canvas.draw_path(&path, &style::brush(brush)?);
                }
                Command::Stroke {
                    path,
                    brush,
                    style,
                    transform,
                } => {
                    set_transform(canvas, *transform, frame.scale)?;
                    canvas.draw_path(&path_for(path), &style::stroke(brush, style)?);
                }
                Command::PushLayer { layer, transform } => {
                    // Commands inside the layer carry absolute transforms. Apply
                    // the filter in device space so Skia won't scale it twice.
                    if !transform
                        .0
                        .iter()
                        .all(|v| ((v * frame.scale) as f32).is_finite())
                    {
                        return Err(RenderError::InvalidGeometry);
                    }
                    canvas.reset_matrix();
                    style::push_layer(canvas, *layer, *transform, frame.scale)?;
                }
                Command::PushClip { path, transform } => {
                    set_transform(canvas, *transform, frame.scale)?;
                    canvas.save();
                    canvas.clip_path(&path_for(path), None, true);
                }
                Command::PopClip | Command::PopLayer => {
                    canvas.restore();
                }
                Command::Image {
                    image,
                    sampling,
                    transform,
                } => {
                    set_transform(canvas, *transform, frame.scale)?;
                    let info = info(image.extent())?;
                    let data = sk::Data::new_with_owner(image.clone());
                    let raster = sk::images::raster_from_data(&info, data, info.min_row_bytes())
                        .ok_or(RenderError::UnsupportedImage)?;
                    let filter = match sampling {
                        ImageSampling::Nearest => sk::FilterMode::Nearest,
                        ImageSampling::Bilinear => sk::FilterMode::Linear,
                    };
                    canvas.draw_image_with_sampling_options(raster, (0., 0.), filter, None);
                }
                Command::Glyphs {
                    run,
                    color,
                    transform,
                } => {
                    set_transform(canvas, *transform, frame.scale)?;
                    used.insert(run.font.id());
                    self.glyphs(canvas, run, *color)?;
                }
            }
        }
        self.faces.retain(|id, _| used.contains(id));
        Ok(())
    }
}

impl OffscreenRenderer for SkiaRenderer {
    fn render(&mut self, scene: &Scene, frame: Frame) -> Result<PixelBuffer, RenderError> {
        frame.validate(self.limits)?;
        scene.validate_at_scale(self.limits, frame.scale)?;
        let mut pixels = PixelBuffer::new(frame.extent, self.limits)?;
        let canvas =
            sk::Canvas::from_raster_direct(&info(frame.extent)?, pixels.pixels_mut(), None, None)
                .ok_or(RenderError::InvalidTarget)?;
        self.draw(&canvas, scene, frame)?;
        drop(canvas);
        Ok(pixels)
    }
}

fn info(extent: Extent) -> Result<sk::ImageInfo, RenderError> {
    let width = i32::try_from(extent.width).map_err(|_| RenderError::InvalidTarget)?;
    let height = i32::try_from(extent.height).map_err(|_| RenderError::InvalidTarget)?;
    Ok(sk::ImageInfo::new(
        (width, height),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    ))
}

fn set_transform(canvas: &sk::Canvas, transform: Affine, scale: f64) -> Result<(), RenderError> {
    let values = transform.0.map(|v| (v * scale) as f32);
    if !values.iter().all(|v| v.is_finite()) {
        return Err(RenderError::InvalidGeometry);
    }
    let [a, b, c, d, x, y] = values;
    canvas
        .reset_matrix()
        .concat(&sk::Matrix::new_all(a, c, x, b, d, y, 0., 0., 1.));
    Ok(())
}

fn rgba(c: Color) -> sk::Color {
    sk::Color::from_argb(c.a, c.r, c.g, c.b)
}

fn paint(color: Color) -> sk::Paint {
    let mut brush = sk::Paint::default();
    brush.set_anti_alias(true).set_color(rgba(color));
    brush
}

fn path_for(path: &Path) -> sk::Path {
    let point = |p: Point| (p.x as f32, p.y as f32);
    let mut out = sk::PathBuilder::new();
    for element in path.elements() {
        match *element {
            PathElement::MoveTo(p) => out.move_to(point(p)),
            PathElement::LineTo(p) => out.line_to(point(p)),
            PathElement::QuadTo(a, b) => out.quad_to(point(a), point(b)),
            PathElement::CubicTo(a, b, c) => out.cubic_to(point(a), point(b), point(c)),
            PathElement::Close => out.close(),
        };
    }
    out.detach()
}

#[cfg(test)]
mod tests;
