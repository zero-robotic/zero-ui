//! Validated interchange snapshots. Applications may keep a different storage model.
use super::*;

/// An explicit style over a UTF-8 range. Missing values inherit the base style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpanStyle {
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    pub font_size: Option<f32>,
    pub families: Option<Vec<String>>,
    pub foreground: Option<Color>,
    pub background: Option<Color>,
    pub underline: Option<bool>,
    pub strikethrough: Option<bool>,
}
impl SpanStyle {
    pub fn validate(&self) -> Result<(), TextError> {
        if self.weight.is_some_and(|w| !(1..=1000).contains(&w))
            || self.font_size.is_some_and(|s| !s.is_finite() || s <= 0.0)
            || self
                .families
                .as_ref()
                .is_some_and(|f| f.is_empty() || f.iter().any(String::is_empty))
        {
            return Err(TextError::InvalidStyle);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct StyleSpan {
    pub range: Range<usize>,
    pub style: SpanStyle,
}

/// Ordered, non-overlapping spans. Gaps inherit the request's base style.
/// Empty spans are rejected; typing attributes belong to the editing session.
#[derive(Clone, Debug, PartialEq)]
pub struct RichText {
    text: String,
    spans: Vec<StyleSpan>,
    pub(super) objects: Vec<InlineObject>,
    pub(super) paragraphs: Vec<ParagraphStyle>,
}
impl Default for RichText {
    fn default() -> Self {
        Self::plain("")
    }
}
impl RichText {
    pub fn new(text: impl Into<String>, spans: Vec<StyleSpan>) -> Result<Self, TextError> {
        let text = text.into();
        let mut end = 0;
        for span in &spans {
            if span.range.start < end
                || span.range.start >= span.range.end
                || !text.is_char_boundary(span.range.start)
                || !text.is_char_boundary(span.range.end)
            {
                return Err(TextError::InvalidSpan);
            }
            span.style.validate()?;
            end = span.range.end;
        }
        let paragraphs = alloc::vec![ParagraphStyle::default(); text.split('\n').count()];
        Ok(Self {
            text,
            spans,
            paragraphs,
            objects: Vec::new(),
        })
    }
    pub fn plain(text: impl Into<String>) -> Self {
        Self::new(text, Vec::new()).expect("plain text has no invalid style spans")
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn spans(&self) -> &[StyleSpan] {
        &self.spans
    }
}

pub struct RichTextRequest<'a> {
    pub text: &'a RichText,
    pub style: &'a TextStyle,
    pub width: TextWidth,
}

/// A drawing layer positioned by the same layout as the glyph runs.
#[derive(Clone, Debug)]
pub struct TextDecoration {
    pub rect: Rect,
    pub color: Option<Color>,
}
#[derive(Clone, Debug)]
pub struct RichTextLayout {
    pub objects: Vec<PositionedObject>,
    pub interactive: InteractiveTextLayout,
    /// One entry per exported glyph run; None inherits the caller's default color.
    pub foregrounds: Vec<Option<Color>>,
    pub backgrounds: Vec<TextDecoration>,
    pub decorations: Vec<TextDecoration>,
}
impl RichTextLayout {
    pub fn paint(&self, painter: &mut Painter<'_>, default_color: Color) {
        for item in &self.backgrounds {
            painter.fill_rect(item.rect, item.color.unwrap_or(default_color));
        }
        self.paint_foreground(painter, default_color);
    }
    /// Draw glyphs and decorations after a caller-owned selection highlight.
    pub fn paint_foreground(&self, painter: &mut Painter<'_>, default_color: Color) {
        for (index, run) in self.interactive.layout.runs.iter().enumerate() {
            painter.glyphs(
                run.clone(),
                self.foregrounds
                    .get(index)
                    .copied()
                    .flatten()
                    .unwrap_or(default_color),
            );
        }
        for object in &self.objects {
            object.paint(painter);
        }
        for item in &self.decorations {
            painter.fill_rect(item.rect, item.color.unwrap_or(default_color));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_utf8_order_and_style() {
        let span = |range| StyleSpan {
            range,
            style: SpanStyle::default(),
        };
        assert!(RichText::new("中文", alloc::vec![span(0..3), span(3..6)]).is_ok());
        for spans in [
            alloc::vec![span(1..3)],
            alloc::vec![span(0..7)],
            alloc::vec![span(3..3)],
            alloc::vec![span(0..6), span(3..6)],
        ] {
            assert_eq!(RichText::new("中文", spans), Err(TextError::InvalidSpan));
        }
        assert_eq!(
            SpanStyle {
                font_size: Some(f32::NAN),
                ..Default::default()
            }
            .validate(),
            Err(TextError::InvalidStyle)
        );
        // Styling a combining mark is legal; caret navigation is still grapheme based.
        assert!(RichText::new("e\u{301}", alloc::vec![span(1..3)]).is_ok());
    }
}
