//! Application-supplied rich import/export. No Markdown/HTML parser in the framework.
use super::*;
use alloc::{rc::Rc, string::String};
use zui_core::api::clipboard::{Clipboard, ClipboardData, ClipboardError, PLAIN_TEXT_MIME};

pub trait RichClipboardCodec {
    /// Preferred import formats, in order. Plain text is always a final fallback.
    fn formats(&self) -> &[&str];
    fn decode(&self, mime: &str, bytes: &[u8]) -> Result<RichText, ClipboardError>;
    /// Plain text fallback is supplied by the session automatically.
    fn encode(&self, selection: &RichText) -> Result<Vec<ClipboardData>, ClipboardError>;
}
#[derive(Clone)]
pub struct ClipboardCodec(pub Rc<dyn RichClipboardCodec>);
impl PartialEq for ClipboardCodec {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
impl core::fmt::Debug for ClipboardCodec {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ClipboardCodec(..)")
    }
}
impl RichEditor {
    pub fn selected_document(&self) -> Result<RichText, RichEditError> {
        Ok(self.document.slice(self.selection.range())?)
    }

    pub fn copy_to(
        &self,
        clipboard: &mut dyn Clipboard,
        codec: Option<&ClipboardCodec>,
    ) -> Result<(), RichEditError> {
        let doc = self.selected_document()?;
        let mut formats = codec
            .map_or_else(|| Ok(Vec::new()), |c| c.0.encode(&doc))
            .map_err(RichEditError::Clipboard)?;
        formats.retain(|f| f.mime != PLAIN_TEXT_MIME);
        formats.push(ClipboardData {
            mime: PLAIN_TEXT_MIME.into(),
            bytes: doc.text().as_bytes().into(),
        });
        if formats
            .iter()
            .fold(0usize, |n, f| n.saturating_add(f.bytes.len()))
            > self.limits.max_text_bytes
        {
            return Err(RichEditError::BudgetExceeded);
        }
        clipboard
            .write_formats(&formats)
            .map_err(RichEditError::Clipboard)
    }
    pub fn paste_from(
        &mut self,
        clipboard: &mut dyn Clipboard,
        codec: Option<&ClipboardCodec>,
    ) -> Result<Option<EditRequest>, RichEditError> {
        if self.preedit.is_some() {
            return Err(RichEditError::Composing);
        }
        if let Some(codec) = codec {
            for mime in codec.0.formats() {
                match clipboard.read_format(mime, self.limits.max_text_bytes) {
                    Ok(bytes) => {
                        if bytes.len() > self.limits.max_text_bytes {
                            return Err(RichEditError::BudgetExceeded);
                        }
                        let doc = codec
                            .0
                            .decode(mime, &bytes)
                            .map_err(RichEditError::Clipboard)?;
                        return self.paste(doc);
                    }
                    Err(ClipboardError::UnsupportedFormat | ClipboardError::NoText) => {}
                    Err(error) => return Err(RichEditError::Clipboard(error)),
                }
            }
        }
        let bytes = clipboard
            .read_format(PLAIN_TEXT_MIME, self.limits.max_text_bytes)
            .map_err(RichEditError::Clipboard)?;
        if bytes.len() > self.limits.max_text_bytes {
            return Err(RichEditError::BudgetExceeded);
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| RichEditError::Clipboard(ClipboardError::ReadFailed))?;
        self.insert(&text, EditKind::Paste)
    }
}
