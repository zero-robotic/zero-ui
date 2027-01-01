use super::{
    Brush, Command, FillRule, GlyphRun, ImageResource, ImageSampling, Layer, Path, Scene,
    StrokeStyle,
};
use crate::types::{Affine, Color, Rect};
use alloc::sync::Arc;
/// Scoped transforms and clips avoid leaking painter state between controls.
pub struct Painter<'a> {
    pub(super) scene: &'a mut Scene,
    pub(super) transform: Affine,
}

impl Painter<'_> {
    pub fn append(&mut self, scene: &Scene) {
        let transform = self.transform;
        Arc::make_mut(&mut self.scene.commands).extend(scene.commands().iter().cloned().map(
            |mut command| {
                match &mut command {
                    Command::Image {
                        transform: local, ..
                    }
                    | Command::Glyphs {
                        transform: local, ..
                    }
                    | Command::Fill {
                        transform: local, ..
                    }
                    | Command::Stroke {
                        transform: local, ..
                    }
                    | Command::PushLayer {
                        transform: local, ..
                    }
                    | Command::PushClip {
                        transform: local, ..
                    } => *local = transform.compose(*local),
                    Command::PopLayer | Command::PopClip => {}
                }
                command
            },
        ));
    }
    pub fn image(&mut self, image: ImageResource, sampling: ImageSampling) {
        Arc::make_mut(&mut self.scene.commands).push(Command::Image {
            image,
            sampling,
            transform: self.transform,
        });
    }
    pub fn glyphs(&mut self, run: GlyphRun, color: Color) {
        Arc::make_mut(&mut self.scene.commands).push(Command::Glyphs {
            run,
            color,
            transform: self.transform,
        });
    }
    pub fn fill(&mut self, path: Path, brush: impl Into<Brush>) {
        self.fill_with_rule(path, brush, FillRule::NonZero);
    }
    pub fn fill_with_rule(&mut self, path: Path, brush: impl Into<Brush>, rule: FillRule) {
        Arc::make_mut(&mut self.scene.commands).push(Command::Fill {
            path,
            brush: brush.into(),
            rule,
            transform: self.transform,
        });
    }
    pub fn fill_rect(&mut self, rect: Rect, brush: impl Into<Brush>) {
        self.fill(Path::rectangle(rect), brush);
    }
    pub fn stroke(&mut self, path: Path, brush: impl Into<Brush>, style: impl Into<StrokeStyle>) {
        Arc::make_mut(&mut self.scene.commands).push(Command::Stroke {
            path,
            brush: brush.into(),
            style: style.into(),
            transform: self.transform,
        });
    }
    pub fn with_layer(&mut self, layer: Layer, draw: impl FnOnce(&mut Painter<'_>)) {
        Arc::make_mut(&mut self.scene.commands).push(Command::PushLayer {
            layer,
            transform: self.transform,
        });
        draw(self);
        Arc::make_mut(&mut self.scene.commands).push(Command::PopLayer);
    }
    pub fn with_transform(&mut self, local: Affine, draw: impl FnOnce(&mut Painter<'_>)) {
        let mut nested = Painter {
            scene: self.scene,
            transform: self.transform.compose(local),
        };
        draw(&mut nested);
    }
    pub fn with_clip(&mut self, path: Path, draw: impl FnOnce(&mut Painter<'_>)) {
        Arc::make_mut(&mut self.scene.commands).push(Command::PushClip {
            path,
            transform: self.transform,
        });
        draw(self);
        Arc::make_mut(&mut self.scene.commands).push(Command::PopClip);
    }
}
