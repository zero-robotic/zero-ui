//! Paint coordinates, widths, dash lengths and filter distances are local logical units.
use super::{Path, PathElement, RenderError};
use crate::types::{Color, Point};
use alloc::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Brush {
    Solid(Color),
    Linear {
        start: Point,
        end: Point,
        stops: Arc<[(f32, Color)]>,
    },
    Radial {
        center: Point,
        radius: f32,
        stops: Arc<[(f32, Color)]>,
    },
}
impl From<Color> for Brush {
    fn from(value: Color) -> Self {
        Self::Solid(value)
    }
}

impl Brush {
    pub(super) fn storage_bytes(&self) -> usize {
        match self {
            Self::Solid(_) => 0,
            Self::Linear { stops, .. } | Self::Radial { stops, .. } => size_of_val(stops.as_ref()),
        }
    }

    pub(super) fn validate(&self) -> Result<(), RenderError> {
        let point = |p: Point| (p.x as f32, p.y as f32);
        let finite = |p| point(p).0.is_finite() && point(p).1.is_finite();
        let stops = match self {
            Self::Solid(_) => return Ok(()),
            Self::Linear { start, end, stops }
                if finite(*start) && finite(*end) && point(*start) != point(*end) =>
            {
                stops
            }
            Self::Radial {
                center,
                radius,
                stops,
            } if finite(*center) && radius.is_finite() && *radius > 0. => stops,
            _ => return Err(RenderError::InvalidGeometry),
        };
        if !(2..=256).contains(&stops.len())
            || stops.iter().any(|(t, _)| !(0.0..=1.0).contains(t))
            || stops.windows(2).any(|s| s[0].0 >= s[1].0)
        {
            return Err(RenderError::InvalidGeometry);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DashPattern {
    /// Alternating positive on/off distances, in pairs.
    pub intervals: Arc<[f32]>,
    pub offset: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StrokeStyle {
    pub width: f64,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f32,
    pub dash: Option<DashPattern>,
}

impl From<f64> for StrokeStyle {
    fn from(width: f64) -> Self {
        Self::new(width)
    }
}
impl DashPattern {
    // Bound the amount of generated geometry, including subpaths restarting the pattern.
    // Manhattan length of each control polygon bounds the corresponding curve length.
    pub(super) fn segments(&self, path: &Path) -> usize {
        let mut start = Point::ZERO;
        let mut current = Point::ZERO;
        let mut length = 0.;
        let mut subpaths = 0usize;
        for &el in path.elements() {
            let mut add = |p: Point| {
                length += (p.x - current.x).abs() + (p.y - current.y).abs();
                current = p;
            };
            match el {
                PathElement::MoveTo(p) => {
                    start = p;
                    current = p;
                    subpaths += 1;
                }
                PathElement::LineTo(p) => add(p),
                PathElement::QuadTo(c, p) => {
                    add(c);
                    add(p);
                }
                PathElement::CubicTo(a, b, p) => {
                    add(a);
                    add(b);
                    add(p);
                }
                PathElement::Close => add(start),
            }
        }
        let period = self.intervals.iter().copied().map(f64::from).sum::<f64>();
        let cycles = (length / period) as usize;
        cycles
            .saturating_add(subpaths)
            .saturating_mul(self.intervals.len())
    }
}

impl StrokeStyle {
    pub const fn new(width: f64) -> Self {
        Self {
            width,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.,
            dash: None,
        }
    }
    pub(super) fn validate(&self) -> Result<(), RenderError> {
        let width = self.width as f32;
        if !width.is_finite()
            || width <= 0.
            || !self.miter_limit.is_finite()
            || self.miter_limit < 1.
        {
            return Err(RenderError::InvalidGeometry);
        }
        if let Some(dash) = &self.dash {
            let v = &dash.intervals;
            if !dash.offset.is_finite()
                || !(2..=256).contains(&v.len())
                || !v.len().is_multiple_of(2)
                || v.iter().any(|x| !x.is_finite() || *x <= 0.)
                || !v.iter().sum::<f32>().is_finite()
            {
                return Err(RenderError::InvalidGeometry);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Difference,
}

/// Blur stays circular in device space. Scale sigma by the mean of the
/// linear transform's singular values, including the frame scale. Transform
/// shadow displacement as a vector, excluding translation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Filter {
    #[default]
    None,
    GaussianBlur {
        sigma: f32,
    },
    DropShadow {
        dx: f32,
        dy: f32,
        sigma: f32,
        color: Color,
    },
}

/// Filter the isolated group's contents, then blend once at the given opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub opacity: f32,
    pub blend: BlendMode,
    pub filter: Filter,
}
impl Default for Layer {
    fn default() -> Self {
        Self {
            opacity: 1.,
            blend: BlendMode::Normal,
            filter: Filter::None,
        }
    }
}
impl Layer {
    pub(super) fn validate(
        self,
        transform: crate::types::Affine,
        scale: f64,
        max_extent: u32,
    ) -> Result<(), RenderError> {
        if !(0.0..=1.0).contains(&self.opacity) {
            return Err(RenderError::InvalidGeometry);
        }
        let extent = self.filter_extent(transform, scale)?;
        if !extent.is_finite() || extent > f64::from(max_extent) {
            return Err(RenderError::SceneTooComplex);
        }
        Ok(())
    }

    /// Conservative filter outset in physical pixels, including shadow displacement.
    pub fn filter_extent(
        self,
        transform: crate::types::Affine,
        scale: f64,
    ) -> Result<f64, RenderError> {
        let (sigma, offset) = match self.filter {
            Filter::None => return Ok(0.),
            Filter::GaussianBlur { sigma } if sigma.is_finite() && sigma > 0. => (sigma, 0.),
            Filter::DropShadow { dx, dy, sigma, .. }
                if dx.is_finite() && dy.is_finite() && sigma.is_finite() && sigma >= 0. =>
            {
                (sigma, dx.abs().max(dy.abs()))
            }
            _ => return Err(RenderError::InvalidGeometry),
        };
        let [a, b, c, d, _, _] = transform.0;
        let stretch = (a.abs() + c.abs()).max(b.abs() + d.abs());
        Ok(scale * stretch * (3. * f64::from(sigma) + f64::from(offset)))
    }
}
