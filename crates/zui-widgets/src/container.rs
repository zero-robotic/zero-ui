//! Layout builders own descriptions only; the runtime owns children and geometry.
use alloc::vec::Vec;
use zui_core::api::{
    layout::{Align, Dimension, Edges, Justify, LayoutKind, LayoutStyle, Track},
    view::{Key, View, ViewSpec},
    widget::{Invalidation, PaintContext, Widget},
};
use zui_render::paint::{Painter, Path};
use zui_render::types::{Color, Point, Rect, Size};

/// A box around zero or one child. Row/column/grid/stack builders use the same surface
/// behavior, with different layout kinds. Backgrounds cover the border box.
pub struct Container {
    style: LayoutStyle,
    children: Vec<View>,
    key: Option<Key>,
    clip: bool,
    kind: LayoutKind,
    background: Option<Color>,
    border: Option<Color>,
    radius: u16,
}
impl Container {
    pub fn new(child: View) -> Self {
        Self::layout(LayoutKind::Column, [child])
    }
    pub fn empty() -> Self {
        Self::layout(LayoutKind::Column, [])
    }
    fn layout(kind: LayoutKind, children: impl IntoIterator<Item = View>) -> Self {
        Self {
            style: LayoutStyle {
                kind,
                ..Default::default()
            },
            children: children.into_iter().collect(),
            key: None,
            clip: false,
            kind,
            background: None,
            border: None,
            radius: 0,
        }
    }
    /// Edit size, padding, alignment, tracks and gaps without erasing defaults.
    /// The constructor owns `kind`; changing it here has no effect.
    pub fn style(mut self, configure: impl FnOnce(&mut LayoutStyle)) -> Self {
        configure(&mut self.style);
        self.style.kind = self.kind;
        self
    }
    /// Set the border-box width in logical units, as a percentage, or by content.
    #[inline]
    pub fn width(mut self, width: Dimension) -> Self {
        self.style.width = width;
        self
    }
    /// Set the border-box height in logical units, as a percentage, or by content.
    #[inline]
    pub fn height(mut self, height: Dimension) -> Self {
        self.style.height = height;
        self
    }
    /// Set equal padding on all four sides, in logical units.
    #[inline]
    pub fn padding(mut self, padding: f32) -> Self {
        self.style.padding = Edges::all(padding);
        self
    }
    /// Set the same horizontal and vertical gap, including between wrapped lines.
    #[inline]
    pub fn gap(self, gap: f64) -> Self {
        self.gap_xy(gap, gap)
    }
    /// Set separate horizontal and vertical gaps, in that order.
    #[inline]
    pub fn gap_xy(mut self, horizontal: f64, vertical: f64) -> Self {
        self.style.gap = Size::new(horizontal, vertical);
        self
    }
    /// Align children across the Flex axis, or vertically in Grid and Stack.
    #[inline]
    pub fn align(mut self, align: Align) -> Self {
        self.style.align = align;
        self
    }
    /// Distribute children along the Flex main axis.
    #[inline]
    pub fn justify(mut self, justify: Justify) -> Self {
        self.style.justify = justify;
        self
    }
    /// Allow a row or column to wrap onto multiple lines.
    #[inline]
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.style.wrap = wrap;
        self
    }
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }
    /// Rounded surface only; use padding to keep children inside the border.
    pub fn radius(mut self, radius: u16) -> Self {
        self.radius = radius;
        self
    }
    pub fn border(mut self, color: Color) -> Self {
        self.border = Some(color);
        self
    }
    pub fn keyed(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }
    pub fn clipped(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }
    pub fn build(self) -> View {
        let mut view = View::new(SurfaceView(self.background, self.border, self.radius))
            .styled(self.style)
            .clipped(self.clip)
            .with_children(self.children);
        view.key = self.key;
        view
    }
}
impl From<Container> for View {
    fn from(container: Container) -> Self {
        container.build()
    }
}

pub fn row(children: impl IntoIterator<Item = View>) -> Container {
    Container::layout(LayoutKind::Row, children)
}
pub fn column(children: impl IntoIterator<Item = View>) -> Container {
    Container::layout(LayoutKind::Column, children)
}
/// Back-to-front child order. Uses the runtime's ordinary paint/hit traversal.
pub fn stack(children: impl IntoIterator<Item = View>) -> Container {
    Container::layout(LayoutKind::Stack, children)
}
pub fn grid(
    columns: impl IntoIterator<Item = Track>,
    children: impl IntoIterator<Item = View>,
) -> Container {
    Container::layout(LayoutKind::Grid, children)
        .style(|style| style.columns = columns.into_iter().collect())
}

struct Surface(Option<Color>, Option<Color>, u16);
impl Widget for Surface {
    fn capabilities(&self) -> zui_core::api::widget::WidgetCapabilities {
        zui_core::api::widget::WidgetCapabilities::STATIC
    }

    fn paint(&self, context: PaintContext, painter: &mut Painter<'_>) {
        if let Some(color) = self.0 {
            painter.fill(
                Path::rounded_rectangle(
                    Rect::new(0.0, 0.0, context.size.width, context.size.height),
                    f64::from(self.2),
                )
                .expect("valid surface bounds"),
                color,
            );
        }
        if let Some(color) = self.1
            && context.size.width > 1.0
            && context.size.height > 1.0
        {
            painter.stroke(
                Path::rounded_rectangle(
                    Rect::new(
                        0.5,
                        0.5,
                        context.size.width - 1.0,
                        context.size.height - 1.0,
                    ),
                    f64::from(self.2),
                )
                .expect("valid surface border"),
                color,
                1.0,
            );
        }
    }
    // Layout-only surfaces do not swallow input in empty areas. Descendants
    // still participate in the runtime's ordinary reverse-order hit traversal.
    fn hit_test(&self, _: Point, _: Size) -> bool {
        false
    }
}
struct SurfaceView(Option<Color>, Option<Color>, u16);
impl ViewSpec for SurfaceView {
    type Widget = Surface;
    fn build(&self) -> Surface {
        Surface(self.0, self.1, self.2)
    }
    fn update(&self, widget: &mut Surface) -> Invalidation {
        if (widget.0, widget.1, widget.2) == (self.0, self.1, self.2) {
            Invalidation::None
        } else {
            *widget = Surface(self.0, self.1, self.2);
            Invalidation::Paint
        }
    }
}
