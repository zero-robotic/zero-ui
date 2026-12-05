//! Application-owned Markdown projection. No Markdown types enter ZUI.
//! This example supports non-nested **bold**, *italic*, `code` and escapes;
//! production applications can replace this module with their own parser/AST.
use zui::api::text::*;
use zui::widgets::rich_edit::EditRequest;

#[derive(Clone, Debug)]
pub struct SourceEdge {
    pub display: usize,
    pub before: usize,
    pub after: usize,
}
#[derive(Clone, Debug)]
pub struct MarkdownModel {
    pub source: String,
    pub document: RichText,
    pub version: u64,
    pub edges: Vec<SourceEdge>,
}
impl MarkdownModel {
    pub fn parse(source: &str) -> Result<Self, TextError> {
        let mut text = String::new();
        let mut spans = Vec::new();
        let mut i = 0;
        while i < source.len() {
            let rest = &source[i..];
            if rest.starts_with('\\') {
                i += 1;
                if let Some(c) = source[i..].chars().next() {
                    text.push(c);
                    i += c.len_utf8();
                } else {
                    text.push('\\');
                }
                continue;
            }
            let marker = ["**", "*", "`"].into_iter().find(|m| rest.starts_with(m));
            if let Some(marker) = marker {
                let body = &rest[marker.len()..];
                if let Some(end) = body.find(marker)
                    && end > 0
                    && !body[..end].contains('\n')
                {
                    let start = text.len();
                    text.push_str(&body[..end]);
                    let style = match marker {
                        "**" => SpanStyle {
                            weight: Some(700),
                            ..Default::default()
                        },
                        "*" => SpanStyle {
                            italic: Some(true),
                            ..Default::default()
                        },
                        _ => SpanStyle {
                            families: Some(vec!["monospace".into()]),
                            ..Default::default()
                        },
                    };
                    spans.push(StyleSpan {
                        range: start..text.len(),
                        style,
                    });
                    i += marker.len() * 2 + end;
                    continue;
                }
            }
            let c = rest.chars().next().unwrap();
            text.push(c);
            i += c.len_utf8();
        }
        let document = RichText::new(text, spans)?;
        Ok(Self::from_document(document, 0))
    }
    /// Canonical source belongs to the application; acknowledged snapshots remain
    /// byte-for-byte identical to the request, preserving composition and history.
    pub fn from_document(document: RichText, version: u64) -> Self {
        let mut source = String::new();
        let mut edges = Vec::new();
        let mut active = String::new();
        for (byte, c) in document.text().char_indices() {
            let style = document
                .spans()
                .iter()
                .find(|s| s.range.contains(&byte))
                .map(|s| &s.style);
            let marker = style.map_or("", |s| {
                if s.families.as_ref().is_some_and(|f| !f.is_empty()) {
                    "`"
                } else if s.weight.is_some_and(|w| w >= 600) {
                    "**"
                } else if s.italic == Some(true) {
                    "*"
                } else {
                    ""
                }
            });
            let before = source.len();
            if marker != active || c == '\n' {
                source.push_str(&active);
                active.clear();
                if c != '\n' {
                    source.push_str(marker);
                    active.push_str(marker);
                }
            }
            let after = source.len();
            edges.push(SourceEdge {
                display: byte,
                before,
                after,
            });
            if matches!(c, '*' | '`' | '\\') && active != "`" {
                source.push('\\');
            }
            source.push(c);
        }
        let before = source.len();
        source.push_str(&active);
        edges.push(SourceEdge {
            display: document.text().len(),
            before,
            after: source.len(),
        });
        Self {
            source,
            document,
            version,
            edges,
        }
    }
    pub fn source_position(&self, position: TextPosition) -> Option<usize> {
        let edge = self
            .edges
            .iter()
            .find(|edge| edge.display == position.byte_index)?;
        Some(match position.affinity {
            TextAffinity::Upstream => edge.before,
            TextAffinity::Downstream => edge.after,
        })
    }
    pub fn accept(&mut self, request: &EditRequest) -> Result<(), &'static str> {
        if request.base_version != self.version {
            return Err("stale request");
        }
        let mut next = self.document.clone();
        for edit in &request.edits {
            next = next.apply(edit).map_err(|_| "invalid edit")?.document;
        }
        if next != request.document {
            return Err("snapshot mismatch");
        }
        *self = Self::from_document(next, request.version);
        Ok(())
    }
}
