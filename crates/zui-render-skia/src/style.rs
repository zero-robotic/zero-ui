use super::{paint, rgba};
use skia_safe::{self as sk, gradient};
use zui_render::{
    paint::{BlendMode, Brush, Filter, Layer, LineCap, LineJoin, StrokeStyle},
    renderer::RenderError,
    types::{Affine, Point},
};

pub(super) fn brush(value: &Brush) -> Result<sk::Paint, RenderError> {
    let stops = match value {
        Brush::Solid(c) => return Ok(paint(*c)),
        Brush::Linear { stops, .. } | Brush::Radial { stops, .. } => stops,
    };
    let (positions, colors): (Vec<_>, Vec<_>) = stops
        .iter()
        .map(|&(t, c)| (t, sk::Color4f::from(rgba(c))))
        .unzip();
    let gradient = gradient::Gradient::new(
        gradient::Colors::new(&colors, Some(&positions), sk::TileMode::Clamp, None),
        gradient::Interpolation {
            in_premul: gradient::interpolation::InPremul::Yes,
            ..Default::default()
        },
    );
    let point = |p: Point| (p.x as f32, p.y as f32);
    let shader = match value {
        Brush::Linear { start, end, .. } => {
            gradient::shaders::linear_gradient((point(*start), point(*end)), &gradient, None)
        }
        Brush::Radial { center, radius, .. } => {
            gradient::shaders::radial_gradient((point(*center), *radius), &gradient, None)
        }
        Brush::Solid(_) => unreachable!(),
    }
    .ok_or(RenderError::InvalidGeometry)?;
    let mut paint = sk::Paint::default();
    paint.set_anti_alias(true).set_shader(shader);
    Ok(paint)
}

pub(super) fn stroke(value: &Brush, style: &StrokeStyle) -> Result<sk::Paint, RenderError> {
    let mut p = brush(value)?;
    p.set_stroke(true)
        .set_stroke_width(style.width as f32)
        .set_stroke_miter(style.miter_limit)
        .set_stroke_cap(match style.cap {
            LineCap::Butt => sk::paint::Cap::Butt,
            LineCap::Round => sk::paint::Cap::Round,
            LineCap::Square => sk::paint::Cap::Square,
        })
        .set_stroke_join(match style.join {
            LineJoin::Miter => sk::paint::Join::Miter,
            LineJoin::Round => sk::paint::Join::Round,
            LineJoin::Bevel => sk::paint::Join::Bevel,
        });
    if let Some(dash) = &style.dash {
        p.set_path_effect(
            sk::PathEffect::dash(&dash.intervals, dash.offset)
                .ok_or(RenderError::InvalidGeometry)?,
        );
    }
    Ok(p)
}

pub(super) fn push_layer(
    canvas: &sk::Canvas,
    layer: Layer,
    transform: Affine,
    scale: f64,
) -> Result<(), RenderError> {
    let mut p = sk::Paint::default();
    p.set_alpha_f(layer.opacity)
        .set_blend_mode(match layer.blend {
            BlendMode::Normal => sk::BlendMode::SrcOver,
            BlendMode::Multiply => sk::BlendMode::Multiply,
            BlendMode::Screen => sk::BlendMode::Screen,
            BlendMode::Overlay => sk::BlendMode::Overlay,
            BlendMode::Darken => sk::BlendMode::Darken,
            BlendMode::Lighten => sk::BlendMode::Lighten,
            BlendMode::Difference => sk::BlendMode::Difference,
        });
    if layer.filter != Filter::None {
        let [a, b, c, d, _, _] = transform.0.map(|value| value * scale);
        // The larger of these two norms is the sum of the singular
        // values, including for reflections and shears.
        let stretch = 0.5 * (a + d).hypot(b - c).max((a - d).hypot(b + c));
        let radius = |sigma: f32| {
            let sigma = (f64::from(sigma) * stretch) as f32;
            (sigma, sigma)
        };
        let filter = match layer.filter {
            Filter::GaussianBlur { sigma } => {
                sk::image_filters::blur(radius(sigma), sk::TileMode::Decal, None, None)
            }
            Filter::DropShadow {
                dx,
                dy,
                sigma,
                color,
            } => sk::image_filters::drop_shadow(
                (
                    (a * f64::from(dx) + c * f64::from(dy)) as f32,
                    (b * f64::from(dx) + d * f64::from(dy)) as f32,
                ),
                radius(sigma),
                rgba(color),
                None,
                None,
                None,
            ),
            Filter::None => unreachable!(),
        }
        .ok_or(RenderError::InvalidGeometry)?;
        p.set_image_filter(filter);
    }
    canvas.save_layer(&sk::canvas::SaveLayerRec::default().paint(&p));
    Ok(())
}
