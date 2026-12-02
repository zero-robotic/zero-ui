use super::*;

/// Temporary display snapshot; never enters history until a commit succeeds.
#[derive(Clone, Debug)]
pub struct Preedit {
    pub document: RichText,
    pub selection: RichSelection,
    pub range: Range<usize>,
    pub show_caret: bool,
}
impl RichEditor {
    pub fn display_document(&self) -> &RichText {
        self.preedit
            .as_ref()
            .map_or(&self.document, |p| &p.document)
    }
    pub fn display_selection(&self) -> RichSelection {
        self.preedit
            .as_ref()
            .map_or(self.selection, |p| p.selection)
    }
    pub fn set_preedit(
        &mut self,
        text: &str,
        cursor: Option<(usize, usize)>,
    ) -> Result<(), RichEditError> {
        if cursor.is_some_and(|(a, b)| !text.is_char_boundary(a) || !text.is_char_boundary(b)) {
            return Err(RichEditError::InvalidPreedit);
        }
        if text.is_empty() {
            self.cancel_preedit();
            return Ok(());
        }
        let mut style = self.current_style();
        style.underline = Some(true);
        let inserted = RichText::new(
            text,
            alloc::vec![StyleSpan {
                range: 0..text.len(),
                style
            }],
        )?;
        let start = self.selection.range().start;
        let document = self
            .document
            .apply(&RichEdit::Replace {
                range: self.selection.range(),
                inserted,
            })?
            .document;
        if payload(&document) > self.limits.max_text_bytes {
            return Err(RichEditError::BudgetExceeded);
        }
        let (a, f) = cursor.unwrap_or((text.len(), text.len()));
        let selection = RichSelection {
            anchor: RichSelection::caret(snap(document.text(), start + a)).anchor,
            focus: RichSelection::caret(snap(document.text(), start + f)).focus,
        };
        let begin = grapheme_boundaries(document.text())
            .take_while(|i| *i <= start)
            .last()
            .unwrap_or(0);
        let end = snap(document.text(), start + text.len());
        self.preedit = Some(Preedit {
            document,
            selection,
            range: begin..end,
            show_caret: cursor.is_some(),
        });
        self.break_typing_group();
        Ok(())
    }
    pub fn cancel_preedit(&mut self) -> bool {
        self.preedit.take().is_some()
    }
    pub fn commit_preedit(&mut self, text: &str) -> Result<Option<EditRequest>, RichEditError> {
        let previous = self.preedit.take();
        match self.insert(text, EditKind::Composition) {
            Ok(result) => Ok(result),
            Err(error) => {
                self.preedit = previous;
                Err(error)
            }
        }
    }
}
