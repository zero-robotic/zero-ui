use crate::{
    event::{EventContext, EventResult, UiEvent},
    layout::Constraints,
    theme::Theme,
    widget::{build_render_node_with_commands, Widget, WidgetId},
};
use zui_core::{Dip, Rect, Size};
use zui_render_api::{CustomLayerId, RenderNode};

/// Backend-neutral viewport for renderer-managed custom graphics.
///
/// The retained tree carries only `CustomLayerId`; OpenGL callbacks and
/// native resources are registered through the renderer's optional OpenGL
/// extension and never become widget state.
pub struct CustomLayerView {
    id: WidgetId,
    layer: CustomLayerId,
    width: Dip,
    height: Dip,
    opacity: f32,
    bounds: Rect,
}

impl CustomLayerView {
    pub fn new(layer: CustomLayerId, width: f32, height: f32) -> Self {
        Self {
            id: WidgetId::new(),
            layer,
            width: Dip(width.max(0.0)),
            height: Dip(height.max(0.0)),
            opacity: 1.0,
            bounds: Rect::default(),
        }
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }
}

impl Widget for CustomLayerView {
    fn id(&self) -> WidgetId {
        self.id
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn measure(&mut self, constraints: Constraints) -> Size {
        let size = constraints.constrain(Size {
            width: self.width,
            height: self.height,
        });
        self.bounds.size = size;
        size
    }

    fn arrange(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    fn event(&mut self, _: &UiEvent, _: &mut EventContext) -> EventResult {
        EventResult::Ignored
    }

    fn build_render_node(&self, theme: &Theme) -> RenderNode {
        build_render_node_with_commands(self.id, self.bounds, theme, |context| {
            context.draw_custom_layer(self.bounds, self.layer, self.opacity);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Constraints;
    use zui_render_api::PaintCommand;

    #[test]
    fn retained_node_contains_only_the_layer_identity() {
        let mut view = CustomLayerView::new(CustomLayerId(42), 320.0, 180.0);
        view.layout(Constraints::loose(Size {
            width: Dip(1_000.0),
            height: Dip(1_000.0),
        }));
        let node = view.build_render_node(&Theme::default());
        assert!(matches!(
            node.commands().first(),
            Some(PaintCommand::CustomLayer {
                layer: CustomLayerId(42),
                ..
            })
        ));
    }
}
