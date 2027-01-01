//! Versioned, atomic edits to display text. Source/AST mapping belongs to the application.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RichSelection {
    pub anchor: TextPosition,
    pub focus: TextPosition,
}
impl RichSelection {
    pub fn caret(byte_index: usize) -> Self {
        let position = TextPosition {
            byte_index,
            affinity: TextAffinity::Downstream,
        };
        Self {
            anchor: position,
            focus: position,
        }
    }
    pub fn range(self) -> Range<usize> {
        self.anchor.byte_index.min(self.focus.byte_index)
            ..self.anchor.byte_index.max(self.focus.byte_index)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum RichEdit {
    Paragraph {
        range: Range<usize>,
        style: ParagraphStyle,
    },
    Replace {
        range: Range<usize>,
        inserted: RichText,
    },
    /// Replace the complete explicit style of this range; defaults clear overrides.
    Format {
        range: Range<usize>,
        style: SpanStyle,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositionMap {
    /// Formatting changes attributes but leaves every byte position intact.
    pub preserves_positions: bool,
    pub old: Range<usize>,
    pub new: Range<usize>,
}
impl PositionMap {
    /// Maps an old-snapshot position. Affinity chooses an edge inside replaced text.
    /// The caller validates the input position against that snapshot first.
    pub fn map(&self, position: TextPosition) -> TextPosition {
        if self.preserves_positions {
            return position;
        }
        let index = position.byte_index;
        let byte_index = if index < self.old.start {
            index
        } else if index > self.old.end {
            self.new.end.saturating_add(index - self.old.end)
        } else if position.affinity == TextAffinity::Upstream {
            self.new.start
        } else {
            self.new.end
        };
        TextPosition {
            byte_index,
            ..position
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct RichChange {
    pub document: RichText,
    /// Exact changed byte range, before and after; formatting preserves byte positions.
    pub map: PositionMap,
    pub text_changed: bool,
}
impl RichText {
    pub fn apply(&self, edit: &RichEdit) -> Result<RichChange, TextError> {
        let range = match edit {
            RichEdit::Replace { range, .. }
            | RichEdit::Format { range, .. }
            | RichEdit::Paragraph { range, .. } => range,
        };
        if range.start > range.end
            || !self.text().is_char_boundary(range.start)
            || !self.text().is_char_boundary(range.end)
        {
            return Err(TextError::InvalidSpan);
        }
        if let RichEdit::Paragraph { style, .. } = edit {
            style.validate()?;
            let first = self.paragraph_index(range.start)?;
            let last = self.paragraph_index(if range.is_empty() {
                range.end
            } else {
                self.text()[..range.end]
                    .char_indices()
                    .last()
                    .map_or(0, |(i, _)| i)
            })?;
            let mut document = self.clone();
            for paragraph in &mut document.paragraphs[first..=last] {
                *paragraph = style.clone();
            }
            let starts: Vec<_> = core::iter::once(0)
                .chain(self.text().match_indices('\n').map(|(i, _)| i + 1))
                .collect();
            let affected =
                starts[first]..starts.get(last + 1).copied().unwrap_or(self.text().len());
            return Ok(RichChange {
                document,
                map: PositionMap {
                    preserves_positions: true,
                    old: affected.clone(),
                    new: affected,
                },
                text_changed: false,
            });
        }
        let mut spans = Vec::new();
        let (text, inserted_len, text_changed) = match edit {
            RichEdit::Replace { inserted, .. } => {
                let mut text = String::new();
                text.push_str(&self.text()[..range.start]);
                text.push_str(inserted.text());
                text.push_str(&self.text()[range.end..]);
                (
                    text,
                    inserted.text().len(),
                    self.text()[range.clone()] != *inserted.text(),
                )
            }
            RichEdit::Paragraph { .. } => unreachable!(),
            RichEdit::Format { style, .. } => {
                style.validate()?;
                (self.text().into(), range.len(), false)
            }
        };
        let new_end = range.start + inserted_len;
        // Preserve both fragments of a style intersected by the edit.
        for span in self.spans() {
            if span.range.start < range.start {
                spans.push(StyleSpan {
                    range: span.range.start..span.range.end.min(range.start),
                    style: span.style.clone(),
                });
            }
        }
        match edit {
            RichEdit::Replace { inserted, .. } => {
                for span in inserted.spans() {
                    spans.push(StyleSpan {
                        range: range.start + span.range.start..range.start + span.range.end,
                        style: span.style.clone(),
                    });
                }
            }
            RichEdit::Format { style, .. }
                if !range.is_empty() && *style != SpanStyle::default() =>
            {
                spans.push(StyleSpan {
                    range: range.clone(),
                    style: style.clone(),
                });
            }
            _ => {}
        }
        for span in self.spans() {
            if span.range.end > range.end {
                spans.push(StyleSpan {
                    range: new_end + span.range.start.max(range.end) - range.end
                        ..new_end + span.range.end - range.end,
                    style: span.style.clone(),
                });
            }
        }
        let mut merged: Vec<StyleSpan> = Vec::new();
        for span in spans {
            if let Some(last) = merged.last_mut()
                && last.range.end == span.range.start
                && last.style == span.style
            {
                last.range.end = span.range.end;
            } else {
                merged.push(span);
            }
        }
        let mut document = RichText::new(text, merged)?;
        if let RichEdit::Replace { inserted, .. } = edit {
            // Index once: scanning every prefix for every output paragraph makes
            // even a one-byte edit quadratic in document length.
            let starts = |text: &str| -> Vec<usize> {
                core::iter::once(0)
                    .chain(
                        text.bytes()
                            .enumerate()
                            .filter_map(|(i, b)| (b == b'\n').then_some(i + 1)),
                    )
                    .collect()
            };
            let old_starts = starts(self.text());
            let inserted_starts = starts(inserted.text());
            let paragraph_at = |starts: &[usize], byte: usize| {
                starts
                    .partition_point(|start| *start <= byte)
                    .saturating_sub(1)
            };
            let inherited = &self.paragraphs[paragraph_at(&old_starts, range.start)];
            let mut start = 0;
            let styles = document
                .text()
                .split('\n')
                .map(|part| {
                    let style = if start <= range.start {
                        self.paragraphs[paragraph_at(&old_starts, start)].clone()
                    } else if start <= new_end {
                        let local = start - range.start;
                        let chosen = &inserted.paragraphs[paragraph_at(&inserted_starts, local)];
                        if *chosen == ParagraphStyle::default() {
                            inherited.clone()
                        } else {
                            chosen.clone()
                        }
                    } else {
                        self.paragraphs[paragraph_at(&old_starts, range.end + start - new_end)]
                            .clone()
                    };
                    start += part.len() + 1;
                    style
                })
                .collect();
            document = document.with_paragraphs(styles)?;
            if range.start == 0 && range.end == self.text().len() {
                document.paragraphs = inserted.paragraph_styles().to_vec();
            }
        } else {
            document.paragraphs = self.paragraphs.clone();
        }
        if let RichEdit::Replace { inserted, .. } = edit {
            let mut objects = Vec::new();
            for object in self.objects() {
                if object.byte_index < range.start {
                    objects.push(object.clone());
                }
            }
            for object in inserted.objects() {
                let mut object = object.clone();
                object.byte_index += range.start;
                objects.push(object);
            }
            for object in self.objects() {
                if object.byte_index >= range.end {
                    let mut object = object.clone();
                    object.byte_index = new_end + object.byte_index - range.end;
                    objects.push(object);
                }
            }
            document = document.with_objects(objects)?;
        } else {
            document.objects = self.objects.clone();
        }
        Ok(RichChange {
            document,
            map: PositionMap {
                preserves_positions: matches!(edit, RichEdit::Format { .. }),
                old: range.clone(),
                new: range.start..new_end,
            },
            text_changed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_splits_and_shifts_styles_and_maps_positions() {
        let bold = SpanStyle {
            weight: Some(700),
            ..Default::default()
        };
        let doc = RichText::new(
            "中文abc",
            alloc::vec![StyleSpan {
                range: 0..9,
                style: bold.clone()
            }],
        )
        .unwrap();
        let change = doc
            .apply(&RichEdit::Replace {
                range: 3..6,
                inserted: RichText::plain("\nx"),
            })
            .unwrap();
        assert_eq!(change.document.text(), "中\nxabc");
        assert_eq!(
            change.document.spans(),
            &[
                StyleSpan {
                    range: 0..3,
                    style: bold.clone()
                },
                StyleSpan {
                    range: 5..8,
                    style: bold
                }
            ]
        );
        assert_eq!(change.map.map(RichSelection::caret(9).focus).byte_index, 8);
        assert!(
            doc.apply(&RichEdit::Replace {
                range: 1..3,
                inserted: RichText::default()
            })
            .is_err()
        );
        let formatted = change
            .document
            .apply(&RichEdit::Format {
                range: 0..8,
                style: SpanStyle::default(),
            })
            .unwrap();
        assert!(formatted.document.spans().is_empty());
        assert!(!formatted.text_changed);
    }
}
