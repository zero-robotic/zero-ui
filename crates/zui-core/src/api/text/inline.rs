use super::*;
use unicode_segmentation::UnicodeSegmentation;
use zui_render::paint::{ImageResource, ImageSampling};
use zui_render::types::Affine;

/// An image occupies exactly one U+FFFC (three UTF-8 bytes) in the display text.
/// Its two caret boundaries are `byte_index` and `byte_index + 3`.
#[derive(Clone, Debug, PartialEq)]
pub struct InlineObject {
    pub byte_index: usize,
    pub image: ImageResource,
    pub size: Size,
    /// Distance from top to baseline, in logical pixels.
    pub baseline: f32,
}
#[derive(Clone, Debug)]
pub struct PositionedObject {
    pub object: InlineObject,
    pub rect: Rect,
}
impl PositionedObject {
    pub fn paint(&self, painter: &mut Painter<'_>) {
        let extent = self.object.image.extent();
        painter.with_transform(
            Affine::translate(self.rect.origin.x, self.rect.origin.y).compose(Affine([
                self.rect.size.width / f64::from(extent.width),
                0.0,
                0.0,
                self.rect.size.height / f64::from(extent.height),
                0.0,
                0.0,
            ])),
            |p| {
                p.image(self.object.image.clone(), ImageSampling::Bilinear);
            },
        );
    }
}
impl RichText {
    /// Objects must be sorted, unique and point at an existing U+FFFC.
    pub fn with_objects(mut self, objects: Vec<InlineObject>) -> Result<Self, TextError> {
        let mut previous = None;
        for object in &objects {
            let i = object.byte_index;
            if previous.is_some_and(|p| p >= i)
                || !self
                    .text()
                    .grapheme_indices(true)
                    .any(|(start, g)| start == i && g == "\u{fffc}")
                || !object.size.is_valid()
                || object.size.width <= 0.0
                || object.size.height <= 0.0
                || object.size.width > f64::from(f32::MAX)
                || object.size.height > f64::from(f32::MAX)
                || !object.baseline.is_finite()
                || object.baseline < 0.0
                || f64::from(object.baseline) > object.size.height
            {
                return Err(TextError::InvalidSpan);
            }
            previous = Some(i);
        }
        self.objects = objects;
        Ok(self)
    }
    pub fn objects(&self) -> &[InlineObject] {
        &self.objects
    }
}
