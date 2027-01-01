//! Overlay scrollbar geometry. No runtime, input routing or layout dependency.
use crate::axis::Axis;
use zui_render::paint::{Painter, Path};
use zui_render::types::{Color, Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarStyle {
    pub width: f64,
    pub min_thumb: f64,
    pub track: Color,
    pub thumb: Color,
    pub dragging: Color,
    pub disabled: Color,
}
impl Default for ScrollbarStyle {
    fn default() -> Self {
        Self {
            width: 8.0,
            min_thumb: 24.0,
            track: Color::rgba(0, 0, 0, 0),
            thumb: Color::rgb(120, 120, 120),
            dragging: Color::rgb(155, 155, 155),
            disabled: Color::rgba(120, 120, 120, 80),
        }
    }
}
impl ScrollbarStyle {
    pub(super) fn valid(self) -> bool {
        self.width.is_finite()
            && self.width > 0.0
            && self.min_thumb.is_finite()
            && self.min_thumb > 0.0
    }
    pub(super) fn geometry(
        self,
        axis: Axis,
        content: Rect,
        offset: f64,
        max: f64,
        shorten: f64,
    ) -> Option<BarGeometry> {
        if !self.valid() || max <= 0.0 || content.size.width <= 0.0 || content.size.height <= 0.0 {
            return None;
        }
        let page = axis.length(content.size);
        let length = (page - shorten).max(0.0);
        if length <= 0.0 {
            return None;
        }
        let cross = axis.other();
        let width = self.width.min(cross.length(content.size));
        let thumb_length = (length * (page / (page + max)))
            .max(self.min_thumb)
            .min(length);
        let start = axis.value(content.origin);
        let cross_start = cross.value(content.origin) + cross.length(content.size) - width;
        let track = axis.rect(start, cross_start, length, width);
        let travel = length - thumb_length;
        let thumb = axis.rect(
            start + offset / max * travel,
            cross_start,
            thumb_length,
            width,
        );
        Some(BarGeometry {
            axis,
            track,
            thumb,
            travel,
        })
    }
}
#[derive(Clone, Copy)]
pub(super) struct BarGeometry {
    pub axis: Axis,
    pub track: Rect,
    pub thumb: Rect,
    pub travel: f64,
}
impl BarGeometry {
    /// Keep the full hit area while painting a narrower, inset capsule.
    pub fn paint(self, painter: &mut Painter<'_>, style: ScrollbarStyle, color: Color) {
        painter.fill_rect(self.track, style.track);
        let inset = (self.axis.other().length(self.thumb.size) * 0.2).min(2.0);
        let rect = Rect::new(
            self.thumb.origin.x + inset,
            self.thumb.origin.y + inset,
            (self.thumb.size.width - inset * 2.0).max(0.0),
            (self.thumb.size.height - inset * 2.0).max(0.0),
        );
        if let Ok(path) = Path::rounded_rectangle(rect, rect.size.width.min(rect.size.height) / 2.0)
        {
            painter.fill(path, color);
        }
    }
    pub fn grab_fraction(self, pointer: Point) -> f64 {
        (self.axis.value(pointer) - self.axis.value(self.thumb.origin))
            / self.axis.length(self.thumb.size)
    }
    pub fn drag_offset(self, pointer: Point, grab_fraction: f64, max: f64) -> Option<f64> {
        if self.travel <= 0.0 || !pointer.is_finite() {
            return None;
        }
        Some(
            ((self.axis.value(pointer)
                - self.axis.value(self.track.origin)
                - grab_fraction * self.axis.length(self.thumb.size))
                / self.travel)
                .clamp(0.0, 1.0)
                * max,
        )
    }
}
