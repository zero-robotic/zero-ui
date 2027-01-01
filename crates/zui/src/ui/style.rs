//! Shared modifiers for ordinary views and tracked regions.
use crate::{
    api::{
        layout::{Align, Dimension, Edges, LayoutStyle},
        view::View,
    },
    app::reactive::Region,
    types::{Color, Size},
    widgets::Container,
};

pub trait LayoutExt: Sized {
    fn map_root(self, edit: impl Fn(View) -> View + 'static) -> Self;
    fn layout(self, edit: impl Fn(&mut LayoutStyle) + 'static) -> Self {
        self.map_root(move |mut v| {
            edit(&mut v.style);
            v
        })
    }
    fn width(self, n: f32) -> Self {
        self.layout(move |s| s.width = Dimension::Length(n))
    }
    fn height(self, n: f32) -> Self {
        self.layout(move |s| s.height = Dimension::Length(n))
    }
    fn min_width(self, n: f32) -> Self {
        self.layout(move |s| s.min_width = Dimension::Length(n))
    }
    fn min_height(self, n: f32) -> Self {
        self.layout(move |s| s.min_height = Dimension::Length(n))
    }
    fn max_width(self, n: f32) -> Self {
        self.layout(move |s| s.max_width = Dimension::Length(n))
    }
    fn max_height(self, n: f32) -> Self {
        self.layout(move |s| s.max_height = Dimension::Length(n))
    }
    fn fill(self) -> Self {
        self.layout(|s| {
            s.width = Dimension::Percent(1.);
            s.height = Dimension::Percent(1.);
        })
    }
    fn padding(self, n: f32) -> Self {
        self.layout(move |s| s.padding = Edges::all(n))
    }
    fn margin(self, n: f32) -> Self {
        self.layout(move |s| s.margin = Edges::all(n))
    }
    fn gap(self, n: f64) -> Self {
        self.layout(move |s| s.gap = Size::new(n, n))
    }
    fn flex(self, n: f32) -> Self {
        self.layout(move |s| s.grow = n)
    }
    fn align_center(self) -> Self {
        self.layout(|s| s.align = Align::Center)
    }
    /// Paint all decoration with a single container. Apply outer sizing after this call.
    fn surface(self, configure: impl Fn(Container) -> Container + 'static) -> Self {
        self.map_root(move |mut v| {
            let key = v.key.take();
            let mut result = configure(Container::new(v)).build();
            if result.key.is_none() {
                result.key = key;
            }
            result
        })
    }
    fn background(self, color: Color) -> Self {
        self.surface(move |c| c.background(color))
    }
}
impl LayoutExt for Region {
    fn map_root(self, edit: impl Fn(View) -> View + 'static) -> Self {
        self.map_view(edit)
    }
}
impl LayoutExt for View {
    fn map_root(self, edit: impl Fn(View) -> View + 'static) -> Self {
        edit(self)
    }
}
