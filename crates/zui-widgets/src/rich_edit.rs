//! Reusable rich editing session. No widget, platform, renderer or Markdown types.
//! The application owns its model; requests can be acknowledged or explicitly replaced.
mod clipboard;
mod composition;
pub use clipboard::{ClipboardCodec, RichClipboardCodec};
mod navigation;
use crate::edit::{EditLimits, grapheme_boundaries};
use alloc::{collections::VecDeque, vec::Vec};
pub use composition::Preedit;
use core::{fmt, ops::Range};
pub use navigation::RichMovement;
use zui_core::api::text::*;

#[derive(Clone, Debug, PartialEq)]
pub enum RichEditError {
    Clipboard(zui_core::api::clipboard::ClipboardError),
    Text(TextError),
    Geometry(TextGeometryError),
    InvalidSelection,
    InvalidPreedit,
    BudgetExceeded,
    StaleAcknowledgement,
    VersionExhausted,
    Composing,
}
impl fmt::Display for RichEditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rich edit error: {self:?}")
    }
}
impl core::error::Error for RichEditError {}
impl From<TextError> for RichEditError {
    fn from(e: TextError) -> Self {
        Self::Text(e)
    }
}
impl From<TextGeometryError> for RichEditError {
    fn from(e: TextGeometryError) -> Self {
        Self::Geometry(e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Paste,
    Format,
    Delete,
    Composition,
    Other,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EditRequest {
    pub base_version: u64,
    pub version: u64,
    pub edits: Vec<RichEdit>,
    /// One sequential position map for each edit, including formatting identities.
    pub maps: Vec<PositionMap>,
    pub selection: RichSelection,
    pub document: RichText,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EditorState {
    pub version: u64,
    pub selection: RichSelection,
    pub current_style: SpanStyle,
    pub composing: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}
#[derive(Clone)]
struct Saved {
    document: RichText,
    selection: RichSelection,
}
struct History {
    before: Saved,
    after: Saved,
    typing: bool,
}

pub struct RichEditor {
    document: RichText,
    selection: RichSelection,
    version: u64,
    acknowledged: u64,
    acknowledged_document: RichText,
    limits: EditLimits,
    undo: VecDeque<History>,
    redo: Vec<History>,
    pending: VecDeque<(u64, RichText)>,
    typing: bool,
    typing_style: Option<SpanStyle>,
    preferred_x: Option<f64>,
    preedit: Option<Preedit>,
}
fn payload(doc: &RichText) -> usize {
    doc.spans().iter().fold(
        doc.text().len()
            + core::mem::size_of_val(doc.paragraph_styles())
            + core::mem::size_of_val(doc.objects()),
        |n, s| {
            n.saturating_add(core::mem::size_of::<StyleSpan>())
                .saturating_add(s.style.families.as_ref().map_or(0, |f| {
                    f.iter()
                        .map(|s| s.len() + core::mem::size_of::<alloc::string::String>())
                        .sum()
                }))
        },
    )
}
fn boundary(text: &str, i: usize) -> bool {
    grapheme_boundaries(text).any(|p| p == i)
}
fn snap(text: &str, i: usize) -> usize {
    grapheme_boundaries(text)
        .find(|p| *p >= i)
        .unwrap_or(text.len())
}
impl RichEditor {
    pub fn new(
        document: RichText,
        version: u64,
        limits: EditLimits,
    ) -> Result<Self, RichEditError> {
        if payload(&document) > limits.max_text_bytes {
            return Err(RichEditError::BudgetExceeded);
        }
        Ok(Self {
            acknowledged_document: document.clone(),
            selection: RichSelection::caret(document.text().len()),
            document,
            version,
            acknowledged: version,
            limits,
            undo: VecDeque::new(),
            redo: Vec::new(),
            pending: VecDeque::new(),
            typing: false,
            typing_style: None,
            preferred_x: None,
            preedit: None,
        })
    }
    pub fn document(&self) -> &RichText {
        &self.document
    }
    pub fn selection(&self) -> RichSelection {
        self.selection
    }
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }
    pub fn state(&self) -> EditorState {
        EditorState {
            version: self.version,
            selection: self.selection,
            current_style: self.current_style(),
            composing: self.preedit.is_some(),
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
        }
    }
    pub fn current_style(&self) -> SpanStyle {
        self.typing_style.clone().unwrap_or_else(|| {
            let p = self.selection.focus;
            self.document
                .spans()
                .iter()
                .find(|s| match p.affinity {
                    TextAffinity::Upstream => {
                        s.range.start < p.byte_index && p.byte_index <= s.range.end
                    }
                    TextAffinity::Downstream => s.range.contains(&p.byte_index),
                })
                .map(|s| s.style.clone())
                .unwrap_or_default()
        })
    }
    pub fn set_typing_style(&mut self, style: SpanStyle) -> Result<(), RichEditError> {
        style.validate()?;
        self.typing_style = Some(style);
        self.break_typing_group();
        Ok(())
    }
    pub fn set_selection(&mut self, selection: RichSelection) -> Result<(), RichEditError> {
        if self.preedit.is_some() {
            return Err(RichEditError::Composing);
        }
        Self::validate_selection(&self.document, selection)?;
        self.selection = selection;
        self.typing_style = None;
        self.preferred_x = None;
        self.break_typing_group();
        Ok(())
    }
    fn validate_selection(doc: &RichText, s: RichSelection) -> Result<(), RichEditError> {
        if !boundary(doc.text(), s.anchor.byte_index) || !boundary(doc.text(), s.focus.byte_index) {
            Err(RichEditError::InvalidSelection)
        } else {
            Ok(())
        }
    }
    pub fn break_typing_group(&mut self) {
        self.typing = false;
    }
    fn saved(&self) -> Saved {
        Saved {
            document: self.document.clone(),
            selection: self.selection,
        }
    }
    /// Apply an atomic group. Ranges are relative to the result of each preceding edit.
    /// Applications can transform or reject these edits before calling this method.
    pub fn transact(
        &mut self,
        edits: Vec<RichEdit>,
        selection: Option<RichSelection>,
        kind: EditKind,
    ) -> Result<Option<EditRequest>, RichEditError> {
        if self.preedit.is_some() {
            return Err(RichEditError::Composing);
        }
        let mut doc = self.document.clone();
        let mut next = self.selection;
        for edit in &edits {
            if let RichEdit::Replace { range, .. } = edit
                && (!boundary(doc.text(), range.start) || !boundary(doc.text(), range.end))
            {
                return Err(RichEditError::InvalidSelection);
            }
            let change = doc.apply(edit)?;
            if payload(&change.document) > self.limits.max_text_bytes {
                return Err(RichEditError::BudgetExceeded);
            }
            if !change.map.preserves_positions {
                next = RichSelection::caret(snap(change.document.text(), change.map.new.end));
                next.anchor.affinity = TextAffinity::Upstream;
                next.focus.affinity = TextAffinity::Upstream;
            }
            doc = change.document;
        }
        if let Some(selection) = selection {
            next = selection;
        }
        Self::validate_selection(&doc, next)?;
        if doc == self.document {
            self.selection = next;
            return Ok(None);
        }
        self.check_request(&doc)?;
        let before = self.saved();
        let after = Saved {
            document: doc.clone(),
            selection: next,
        };
        let merge = kind == EditKind::Typing
            && self.typing
            && self
                .undo
                .back()
                .is_some_and(|h| h.typing && h.after.selection == before.selection);
        self.redo.clear();
        if merge {
            self.undo.back_mut().unwrap().after = after;
        } else {
            self.undo.push_back(History {
                before,
                after,
                typing: kind == EditKind::Typing,
            });
        }
        self.trim_history();
        self.typing = kind == EditKind::Typing;
        self.publish(doc, next, edits).map(Some)
    }
    fn check_request(&self, doc: &RichText) -> Result<(), RichEditError> {
        self.version
            .checked_add(1)
            .ok_or(RichEditError::VersionExhausted)?;
        // Pending optimistic snapshots have a separate bounded acknowledgement queue.
        if self.pending.len() >= self.limits.max_history_entries.max(1)
            || self
                .pending
                .iter()
                .fold(payload(doc), |n, (_, d)| n.saturating_add(payload(d)))
                > self.limits.max_text_bytes.saturating_mul(2)
        {
            return Err(RichEditError::BudgetExceeded);
        }
        Ok(())
    }
    fn publish(
        &mut self,
        doc: RichText,
        selection: RichSelection,
        edits: Vec<RichEdit>,
    ) -> Result<EditRequest, RichEditError> {
        let mut source = self.document.clone();
        let mut maps = Vec::with_capacity(edits.len());
        for edit in &edits {
            let change = source.apply(edit)?;
            maps.push(change.map);
            source = change.document;
        }
        let base_version = self.version;
        self.version = self
            .version
            .checked_add(1)
            .ok_or(RichEditError::VersionExhausted)?;
        self.document = doc;
        self.selection = selection;
        self.preferred_x = None;
        self.pending
            .push_back((self.version, self.document.clone()));
        Ok(EditRequest {
            base_version,
            version: self.version,
            edits,
            maps,
            selection,
            document: self.document.clone(),
        })
    }
    fn trim_history(&mut self) {
        while self.undo.len() + self.redo.len() > self.limits.max_history_entries
            || self.undo.iter().chain(&self.redo).fold(0usize, |n, h| {
                n.saturating_add(payload(&h.before.document))
                    .saturating_add(payload(&h.after.document))
            }) > self.limits.max_history_bytes
        {
            if self.undo.pop_front().is_none() {
                self.redo.clear();
                break;
            }
        }
    }
    /// Acknowledgement preserves newer optimistic edits, history, selection and IME.
    /// A mismatched snapshot is not silently treated as acknowledgement.
    pub fn acknowledge(&mut self, version: u64, document: &RichText) -> Result<(), RichEditError> {
        if version == self.acknowledged {
            return if document == &self.acknowledged_document {
                Ok(())
            } else {
                Err(RichEditError::StaleAcknowledgement)
            };
        }
        let Some(index) = self
            .pending
            .iter()
            .position(|(v, d)| *v == version && d == document)
        else {
            return Err(RichEditError::StaleAcknowledgement);
        };
        self.pending.drain(..=index);
        self.acknowledged = version;
        self.acknowledged_document = document.clone();
        Ok(())
    }
    /// Explicit replacement starts a new session, cancelling preedit and history.
    /// Rejected edits should be resolved with this operation, never an implicit reset.
    pub fn replace_external(
        &mut self,
        document: RichText,
        version: u64,
        selection: RichSelection,
    ) -> Result<(), RichEditError> {
        Self::validate_selection(&document, selection)?;
        let mut replacement = Self::new(document, version, self.limits)?;
        replacement.selection = selection;
        *self = replacement;
        Ok(())
    }
    pub fn insert(
        &mut self,
        text: &str,
        kind: EditKind,
    ) -> Result<Option<EditRequest>, RichEditError> {
        let style = self.current_style();
        let spans = if text.is_empty() || style == SpanStyle::default() {
            Vec::new()
        } else {
            alloc::vec![StyleSpan {
                range: 0..text.len(),
                style
            }]
        };
        self.transact(
            alloc::vec![RichEdit::Replace {
                range: self.selection.range(),
                inserted: RichText::new(text, spans)?
            }],
            None,
            kind,
        )
    }
    pub fn paste(&mut self, inserted: RichText) -> Result<Option<EditRequest>, RichEditError> {
        self.transact(
            alloc::vec![RichEdit::Replace {
                range: self.selection.range(),
                inserted
            }],
            None,
            EditKind::Paste,
        )
    }
    pub fn format(&mut self, style: SpanStyle) -> Result<Option<EditRequest>, RichEditError> {
        if self.selection.range().is_empty() {
            self.set_typing_style(style)?;
            return Ok(None);
        }
        self.transact(
            alloc::vec![RichEdit::Format {
                range: self.selection.range(),
                style
            }],
            Some(self.selection),
            EditKind::Format,
        )
    }
    pub fn delete_range(
        &mut self,
        range: Range<usize>,
    ) -> Result<Option<EditRequest>, RichEditError> {
        self.transact(
            alloc::vec![RichEdit::Replace {
                range,
                inserted: RichText::default()
            }],
            None,
            EditKind::Delete,
        )
    }
    pub fn undo(&mut self) -> Result<Option<EditRequest>, RichEditError> {
        self.restore(false)
    }
    pub fn redo(&mut self) -> Result<Option<EditRequest>, RichEditError> {
        self.restore(true)
    }
    fn restore(&mut self, redo: bool) -> Result<Option<EditRequest>, RichEditError> {
        if self.preedit.is_some() {
            return Err(RichEditError::Composing);
        }
        let Some(history) = (if redo {
            self.redo.last()
        } else {
            self.undo.back()
        }) else {
            return Ok(None);
        };
        let saved = if redo {
            &history.after
        } else {
            &history.before
        };
        self.check_request(&saved.document)?;
        let saved = saved.clone();
        let edit = RichEdit::Replace {
            range: 0..self.document.text().len(),
            inserted: saved.document.clone(),
        };
        let history = if redo {
            self.redo.pop().unwrap()
        } else {
            self.undo.pop_back().unwrap()
        };
        if redo {
            self.undo.push_back(history);
        } else {
            self.redo.push(history);
        }
        self.typing = false;
        self.publish(saved.document, saved.selection, alloc::vec![edit])
            .map(Some)
    }
}
