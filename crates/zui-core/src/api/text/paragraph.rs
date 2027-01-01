use super::*;

/// Paragraph decorations do not insert characters or alter byte positions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParagraphStyle {
    pub align: Option<TextAlign>,
    pub line_height: Option<f32>,
    pub space_before: f32,
    pub space_after: f32,
    /// Logical start-edge indentation; negative values protrude from the start edge.
    pub indent: f32,
    /// Indent continuation lines instead of the first line.
    pub hanging: bool,
}
impl ParagraphStyle {
    pub fn validate(&self) -> Result<(), TextError> {
        if self.line_height.is_some_and(|h| !h.is_finite() || h <= 0.0)
            || !self.space_before.is_finite()
            || self.space_before < 0.0
            || !self.space_after.is_finite()
            || self.space_after < 0.0
            || !self.indent.is_finite()
        {
            return Err(TextError::InvalidStyle);
        }
        Ok(())
    }
}
impl RichText {
    /// One entry for each LF-delimited paragraph, including the final empty paragraph.
    pub fn with_paragraphs(mut self, styles: Vec<ParagraphStyle>) -> Result<Self, TextError> {
        if styles.len() != self.text().split('\n').count() {
            return Err(TextError::InvalidSpan);
        }
        for style in &styles {
            style.validate()?;
        }
        self.paragraphs = styles;
        Ok(self)
    }
    pub fn paragraph_styles(&self) -> &[ParagraphStyle] {
        &self.paragraphs
    }
    pub fn paragraph_index(&self, byte: usize) -> Result<usize, TextError> {
        if !self.text().is_char_boundary(byte) {
            return Err(TextError::InvalidSpan);
        }
        Ok(self.text()[..byte].bytes().filter(|b| *b == b'\n').count())
    }
    /// Slice a validated UTF-8 range, clipping styles and retaining paragraph attributes.
    pub fn slice(&self, range: Range<usize>) -> Result<Self, TextError> {
        if range.start > range.end
            || !self.text().is_char_boundary(range.start)
            || !self.text().is_char_boundary(range.end)
        {
            return Err(TextError::InvalidSpan);
        }
        let spans = self
            .spans()
            .iter()
            .filter_map(|span| {
                let start = span.range.start.max(range.start);
                let end = span.range.end.min(range.end);
                (start < end).then(|| StyleSpan {
                    range: start - range.start..end - range.start,
                    style: span.style.clone(),
                })
            })
            .collect();
        let first = self.paragraph_index(range.start)?;
        let last = self.paragraph_index(range.end)?;
        let objects = self
            .objects()
            .iter()
            .filter(|o| range.contains(&o.byte_index))
            .map(|o| {
                let mut o = o.clone();
                o.byte_index -= range.start;
                o
            })
            .collect();
        Self::new(&self.text()[range], spans)?
            .with_paragraphs(self.paragraphs[first..=last].to_vec())?
            .with_objects(objects)
    }
}
