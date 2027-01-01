use super::*;
use zui_core::api::text::{RichTextLayout, RichTextRequest, TextDecoration};
use zui_render::types::Rect;

impl ParleyText {
    pub(crate) fn rich_layout(
        &mut self,
        request: RichTextRequest<'_>,
    ) -> Result<RichTextLayout, TextError> {
        let paragraph = &request.text.paragraph_styles()[0];
        let mut style = request.style.clone();
        if let Some(align) = paragraph.align {
            style.align = align;
        }
        if let Some(height) = paragraph.line_height {
            style.line_height = height;
        }
        // Keep UTF-8 byte offsets identical. The zero-width placeholder avoids
        // drawing a replacement glyph; the in-flow box provides the advance.
        let mut projected = request.text.text().to_owned();
        for object in request.text.objects() {
            projected.replace_range(object.byte_index..object.byte_index + 3, "\u{200b}");
        }
        let plain = TextRequest {
            text: &projected,
            style: &style,
            width: request.width,
        };
        let shaped = self.shape_paragraph(
            &plain,
            request.text.spans(),
            paragraph,
            request.text.objects(),
        );
        self.fonts.source_cache.prune(0, false);
        let shaped = shaped?;
        let layout = self.export(&shaped)?;
        let mut objects = Vec::new();
        let mut foregrounds = Vec::new();
        let mut backgrounds = Vec::new();
        let mut decorations = Vec::new();
        for line in shaped.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::InlineBox(boxed) = &item
                    && let Some(object) = request.text.objects().get(boxed.id as usize)
                {
                    objects.push(zui_core::api::text::PositionedObject {
                        object: object.clone(),
                        rect: Rect::new(
                            f64::from(boxed.x),
                            f64::from(boxed.y),
                            f64::from(boxed.width),
                            f64::from(boxed.height),
                        ),
                    });
                }
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let style = run.style();
                let span = style
                    .brush
                    .checked_sub(1)
                    .and_then(|i| request.text.spans().get(i));
                let foreground = span.and_then(|s| s.style.foreground);
                foregrounds.push(foreground);
                let x = f64::from(run.offset());
                let width = f64::from(run.advance());
                if let Some(color) = span.and_then(|s| s.style.background) {
                    backgrounds.push(TextDecoration {
                        rect: Rect::new(
                            x,
                            f64::from(line.metrics().block_min_coord),
                            width,
                            f64::from(line.metrics().line_height),
                        ),
                        color: Some(color),
                    });
                }
                for (decoration, strike) in
                    [(&style.underline, false), (&style.strikethrough, true)]
                {
                    if let Some(decoration) = decoration {
                        let metrics = run.run().font_metrics();
                        let offset = decoration.offset.unwrap_or(if strike {
                            metrics.strikethrough_offset
                        } else {
                            metrics.underline_offset
                        });
                        let thickness = decoration.size.unwrap_or(if strike {
                            metrics.strikethrough_size
                        } else {
                            metrics.underline_size
                        });
                        decorations.push(TextDecoration {
                            rect: Rect::new(
                                x,
                                f64::from(run.baseline() - offset),
                                width,
                                f64::from(thickness.max(1.0)),
                            ),
                            color: foreground,
                        });
                    }
                }
            }
        }
        let geometry = Arc::new(geometry::ParleyGeometry::with_objects(
            shaped,
            request.text.text(),
            objects.clone(),
        ));
        Ok(RichTextLayout {
            objects,
            interactive: InteractiveTextLayout { layout, geometry },
            foregrounds,
            backgrounds,
            decorations,
        })
    }
}
