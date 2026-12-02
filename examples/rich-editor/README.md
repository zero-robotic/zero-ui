# Rich editor integration example

Run `cargo run -p rich-editor -- cpu` (or `gpu`). Click the editing surface;
Cmd/Ctrl+B and I format a selection, Cmd/Ctrl+Z undoes, and the lower panel
shows application-owned Markdown source. Resize and scroll during Chinese
composition to exercise candidate positioning and normal version acknowledgements.

The application replays every `EditRequest` against its own snapshot and validates
the resulting document before acknowledging that exact version. It never changes
`session` during normal editing. The widget owns interaction state; the application
owns storage and Markdown rules. No TextInput internals are copied.

`MarkdownModel` is deliberately a small, non-nested Markdown example, not a
CommonMark parser. It imports bold, italic and inline code, and exports a canonical
representation with UTF-8 display-to-source edge mappings. Unsupported combinations
of attributes remain in the rich snapshot but are not all expressible in this
example's Markdown serialization. Production applications should replace this
module with their AST/parser and serialization policy. Source formatting is
canonicalized on import; this example does not preserve original marker spelling.

The `projection` tests cover hidden-marker affinity, invalid UTF-8 positions,
application-side transaction replay, stale request rejection, acknowledgement
during preedit, undo/redo, cross-paragraph paste and formatting.
