//! Conservative physical coverage. Unknown ink can never be culled.
use crate::{
    paint::{Command, Path, PathElement},
    renderer::{DamageRect, Frame, FrameDamage},
    types::{Affine, Point, Rect},
};
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    Empty,
    Known(DamageRect),
    Unknown,
}

impl Coverage {
    pub fn clip(rect: Rect, frame: Frame) -> Self {
        let a = rect.origin;
        Self::pixels(
            a,
            Point::new(a.x + rect.size.width, a.y + rect.size.height),
            frame,
            0.,
        )
    }

    fn pixels(a: Point, b: Point, frame: Frame, pad: f64) -> Self {
        let edge = |x: f64, limit: u32, upper: bool| {
            let p = x * frame.scale + if upper { pad } else { -pad };
            let n = p as u32;
            n.saturating_add(u32::from(upper && p > n as f64))
                .min(limit)
        };
        let x = edge(a.x, frame.extent.width, false);
        let y = edge(a.y, frame.extent.height, false);
        let right = edge(b.x, frame.extent.width, true);
        let bottom = edge(b.y, frame.extent.height, true);
        if right <= x || bottom <= y {
            return Self::Empty;
        }
        Self::Known(DamageRect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }

    pub fn ink<'a>(
        commands: impl Iterator<Item = &'a Command>,
        origin: Point,
        frame: Frame,
    ) -> Self {
        let mut min = Point::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut clips = 0;
        for command in commands {
            let (path, transform, width) = match command {
                Command::PushClip { path, transform } => {
                    clips += 1;
                    if clips > 1 {
                        continue;
                    }
                    (path, transform, 0.)
                }
                Command::PopClip => {
                    clips -= 1;
                    continue;
                }
                _ if clips > 0 => continue,
                Command::Fill {
                    path, transform, ..
                } => (path, transform, 0.),
                Command::Stroke {
                    path,
                    transform,
                    style,
                    ..
                } => (
                    path,
                    transform,
                    style.width * f64::from(style.miter_limit.max(2.)),
                ),
                Command::PushLayer { .. } | Command::PopLayer => continue,
                Command::Image {
                    image, transform, ..
                } => {
                    let size = image.extent();
                    let rect = Rect::new(0., 0., size.width.into(), size.height.into());
                    if !include(&Path::rectangle(rect), *transform, 0., &mut min, &mut max) {
                        return Self::Unknown;
                    }
                    continue;
                }
                Command::Glyphs { .. } => return Self::Unknown,
            };
            if !include(path, *transform, width, &mut min, &mut max) {
                return Self::Unknown;
            }
        }
        if min.x == f64::INFINITY {
            return Self::Empty;
        }
        Self::pixels(
            Point::new(origin.x + min.x, origin.y + min.y),
            Point::new(origin.x + max.x, origin.y + max.y),
            frame,
            2.,
        )
    }

    pub fn union(self, other: Self) -> Self {
        match (self, other) {
            (Self::Empty, r) | (r, Self::Empty) => r,
            (Self::Known(a), Self::Known(b)) => Self::Known(union(a, b)),
            _ => Self::Unknown,
        }
    }

    pub fn merge_into(self, regions: &mut Vec<DamageRect>) -> bool {
        let Self::Known(mut r) = self else {
            return false;
        };
        let mut i = 0;
        while i < regions.len() {
            let old = regions[i];
            // Coalesce abutting rows or columns without adding clean pixels.
            if overlaps(r, old) || union(r, old).pixels() == r.pixels().saturating_add(old.pixels())
            {
                r = union(r, old);
                regions.swap_remove(i);
                i = 0;
            } else {
                i += 1;
            }
        }
        regions.push(r);
        regions.len() <= FrameDamage::MAX_REGIONS
    }

    pub fn intersects(self, regions: &[DamageRect]) -> bool {
        match self {
            Self::Empty => false,
            Self::Unknown => true,
            Self::Known(r) => regions.iter().any(|other| overlaps(r, *other)),
        }
    }
}

fn union(a: DamageRect, b: DamageRect) -> DamageRect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    DamageRect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

fn overlaps(a: DamageRect, b: DamageRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

// The control hull encloses each Bézier. Expand it by the transformed stroke.
fn include(path: &Path, transform: Affine, width: f64, min: &mut Point, max: &mut Point) -> bool {
    let [a, b, c, d, _, _] = transform.0;
    let hx = width * (a.abs() + c.abs());
    let hy = width * (b.abs() + d.abs());
    let mut point = |p| {
        let p = transform.apply(p);
        min.x = min.x.min(p.x - hx);
        min.y = min.y.min(p.y - hy);
        max.x = max.x.max(p.x + hx);
        max.y = max.y.max(p.y + hy);
        p.is_finite() && hx.is_finite() && hy.is_finite()
    };
    path.elements().iter().all(|el| match *el {
        PathElement::MoveTo(p) | PathElement::LineTo(p) => point(p),
        PathElement::QuadTo(c, p) => point(c) && point(p),
        PathElement::CubicTo(a, b, p) => point(a) && point(b) && point(p),
        PathElement::Close => true,
    })
}
