//! Text clipboard contract; implementations are injected by application assembly.
use alloc::{string::String, vec::Vec};
use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardError {
    Unavailable,
    NoText,
    UnsupportedFormat,
    BudgetExceeded,
    ReadFailed,
    WriteFailed,
}
impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "clipboard error: {self:?}")
    }
}
impl core::error::Error for ClipboardError {}

/// Portable MIME-tagged payload. Formats and codecs are chosen by the application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardData {
    pub mime: String,
    pub bytes: Vec<u8>,
}
pub const PLAIN_TEXT_MIME: &str = "text/plain;charset=utf-8";
pub trait Clipboard {
    /// Optional custom-format access. The default supports UTF-8 plain text only.
    fn read_format(&mut self, mime: &str, max_bytes: usize) -> Result<Vec<u8>, ClipboardError> {
        if mime != PLAIN_TEXT_MIME {
            return Err(ClipboardError::UnsupportedFormat);
        }
        self.read_text(max_bytes).map(String::into_bytes)
    }
    /// Write alternative representations of the same selection. Plain-only
    /// adapters accept the plain fallback; adapters can override for rich formats.
    fn write_formats(&mut self, formats: &[ClipboardData]) -> Result<(), ClipboardError> {
        let plain = formats
            .iter()
            .find(|f| f.mime == PLAIN_TEXT_MIME)
            .ok_or(ClipboardError::UnsupportedFormat)?;
        let text = core::str::from_utf8(&plain.bytes).map_err(|_| ClipboardError::WriteFailed)?;
        self.write_text(text)
    }

    /// UTF-8 output must not exceed max_bytes. This is a returned-text limit,
    /// not a guarantee about allocations inside the operating system.
    fn read_text(&mut self, max_bytes: usize) -> Result<String, ClipboardError>;
    /// Success means the text was accepted. Callers must not delete cut text
    /// until this returns Ok; an error does not guarantee OS clipboard rollback.
    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError>;
}

pub struct UnavailableClipboard;
impl Clipboard for UnavailableClipboard {
    fn read_text(&mut self, _: usize) -> Result<String, ClipboardError> {
        Err(ClipboardError::Unavailable)
    }
    fn write_text(&mut self, _: &str) -> Result<(), ClipboardError> {
        Err(ClipboardError::Unavailable)
    }
}
