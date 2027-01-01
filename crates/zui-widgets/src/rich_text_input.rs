//! A standard rich editor surface over the public, independently reusable session.
use crate::theme::{Theme, TypeRole};
use crate::{
    TextInputStyle, TextView,
    edit::{EditLimits, Movement},
    rich_edit::*,
};
use alloc::vec::Vec;
use zui_core::api::{
    action::{ActionId, WidgetAction},
    clipboard::{Clipboard, UnavailableClipboard},
    event::*,
    layout::{AvailableSpace, LayoutError},
    text::*,
    view::ViewSpec,
    widget::*,
};
use zui_render::paint::{Painter, Path};
use zui_render::types::{Affine, Point, Rect, Size};

#[derive(Clone, Debug, PartialEq)]
pub struct RichTextInputView {
    pub document: RichText,
    /// Echo EditRequest.version with its accepted snapshot.
    pub version: u64,
    /// Change only for an explicit external replacement, not an acknowledgement.
    pub session: u64,
    pub text_style: TextStyle,
    pub style: TextInputStyle,
    pub action: ActionId,
    pub disabled: bool,
    pub read_only: bool,
    pub visible_lines: u16,
    pub limits: EditLimits,
    pub clipboard_codec: Option<ClipboardCodec>,
}
impl RichTextInputView {
    pub fn themed(
        theme: &Theme,
        document: RichText,
        families: Vec<alloc::string::String>,
        action: ActionId,
    ) -> Self {
        let label = TextView::themed(theme, "", families, TypeRole::Body);
        Self {
            document,
            version: 0,
            session: 0,
            text_style: label.style,
            style: TextInputStyle::from_theme(theme),
            action,
            disabled: false,
            read_only: false,
            visible_lines: 6,
            limits: EditLimits::default(),
            clipboard_codec: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum RichTextInputEvent {
    Edit(EditRequest),
    State(EditorState),
    Rejected(RichEditError),
}

pub struct RichTextInput {
    properties: RichTextInputView,
    editor: Result<RichEditor, RichEditError>,
    sync_error: Option<RichEditError>,
    prepared: Option<RichTextLayout>,
    document_layout: crate::rich_viewport::RichViewport,
    viewport: Size,
    scroll_y: f64,
    focused: bool,
    dragging: bool,
    reveal: bool,
    generation: u64,
}
impl RichTextInput {
    pub fn editor(&self) -> Result<&RichEditor, &RichEditError> {
        self.editor.as_ref()
    }
    pub fn sync_error(&self) -> Option<&RichEditError> {
        self.sync_error.as_ref()
    }
    pub fn viewport_stats(&self) -> crate::rich_viewport::ViewportStats {
        self.document_layout.stats()
    }
    pub fn vertical_scroll(&self) -> f64 {
        self.scroll_y
    }
    fn bounds(&self, rect: Rect) -> Rect {
        let x = f64::from(self.properties.style.padding_x);
        let y = f64::from(self.properties.style.padding_y);
        Rect::new(
            rect.origin.x + x,
            rect.origin.y + y,
            (rect.size.width - 2.0 * x).max(0.0),
            (rect.size.height - 2.0 * y).max(0.0),
        )
    }
    fn shape(
        &mut self,
        text: &mut dyn TextService,
        id: zui_render::types::NodeId,
    ) -> Result<(), LayoutError> {
        let e = self
            .editor
            .as_ref()
            .map_err(|_| LayoutError::Text(id, TextError::BudgetExceeded))?;
        let (prepared, offset) = self
            .document_layout
            .prepare(
                text,
                e.display_document(),
                &self.properties.text_style,
                self.viewport,
                self.scroll_y,
                e.display_selection(),
                self.reveal,
            )
            .map_err(|e| LayoutError::Text(id, e))?;
        self.prepared = Some(prepared);
        self.scroll_y = offset;
        self.reveal = false;
        Ok(())
    }
    fn hit(&mut self, c: EventContext, extend: bool) -> Result<(), RichEditError> {
        let (Some(point), Some(geometry), Some(p)) =
            (c.local_position, c.geometry, self.prepared.as_ref())
        else {
            return Ok(());
        };
        let bounds = self.bounds(geometry.content_bounds);
        let point = Point::new(
            point.x - bounds.origin.x,
            point.y - bounds.origin.y + self.scroll_y,
        );
        let e = self.editor.as_mut().map_err(|e| e.clone())?;
        let selection = e.selection_at(point, extend, &p.interactive, e.version())?;
        e.set_selection(selection)?;
        self.reveal = true;
        Ok(())
    }
}
impl ViewSpec for RichTextInputView {
    type Widget = RichTextInput;
    fn build(&self) -> RichTextInput {
        RichTextInput {
            properties: self.clone(),
            editor: RichEditor::new(self.document.clone(), self.version, self.limits),
            sync_error: None,
            prepared: None,
            document_layout: Default::default(),
            viewport: Size::new(240.0, 120.0),
            scroll_y: 0.0,
            focused: false,
            dragging: false,
            reveal: true,
            generation: 0,
        }
    }
    fn update(&self, w: &mut RichTextInput) -> Invalidation {
        let replaced = self.session != w.properties.session || self.limits != w.properties.limits;
        if replaced {
            w.editor = RichEditor::new(self.document.clone(), self.version, self.limits);
            w.document_layout = Default::default();
            w.sync_error = None;
            w.prepared = None;
            w.scroll_y = 0.0;
            w.reveal = true;
            w.dragging = false;
            w.generation = w.generation.wrapping_add(1);
        } else if self.document != w.properties.document || self.version != w.properties.version {
            w.sync_error = w
                .editor
                .as_mut()
                .map_err(|e| e.clone())
                .and_then(|e| e.acknowledge(self.version, &self.document))
                .err();
        }
        let reshaped =
            self.text_style != w.properties.text_style || self.style != w.properties.style;
        if reshaped {
            w.prepared = None;
        }
        if (self.disabled || self.read_only) && !(w.properties.disabled || w.properties.read_only) {
            if let Ok(e) = &mut w.editor {
                e.cancel_preedit();
            }
            w.prepared = None;
            w.dragging = false;
            w.generation = w.generation.wrapping_add(1);
        }
        let changed = self != &w.properties;
        w.properties = self.clone();
        if w.prepared.is_none() || replaced || reshaped {
            Invalidation::Layout
        } else if changed {
            Invalidation::Paint
        } else {
            Invalidation::None
        }
    }
}
impl Widget for RichTextInput {
    fn enabled(&self) -> bool {
        !self.properties.disabled
    }
    fn focusable(&self) -> bool {
        self.enabled()
    }
    fn measure(&mut self, c: MeasureContext) -> Result<Size, LayoutError> {
        let width = c
            .input
            .known_width
            .unwrap_or(match c.input.available_width {
                AvailableSpace::Definite(w) => w.min(self.properties.style.natural_width),
                _ => self.properties.style.natural_width,
            });
        let height = c.input.known_height.unwrap_or(
            self.properties.visible_lines.max(1) as f32
                * self.properties.text_style.font_size
                * self.properties.text_style.line_height
                + 2.0 * f32::from(self.properties.style.padding_y),
        );
        let size = Size::new(f64::from(width), f64::from(height));
        let viewport = self
            .bounds(Rect::new(0.0, 0.0, size.width, size.height))
            .size;
        if viewport.width != self.viewport.width {
            self.prepared = None;
        }
        self.viewport = viewport;
        self.shape(c.text, c.id)?;
        Ok(size)
    }
    fn prepare(&mut self, c: PrepareContext) -> Result<(), LayoutError> {
        let viewport = self
            .bounds(Rect::new(
                0.0,
                0.0,
                c.content_size.width,
                c.content_size.height,
            ))
            .size;
        if viewport.width != self.viewport.width {
            self.prepared = None;
        }
        self.viewport = viewport;
        self.shape(c.text, c.id)
    }
    fn paint(&self, c: PaintContext, painter: &mut Painter<'_>) {
        painter.fill_rect(c.content_bounds, self.properties.style.background);
        let (Some(p), Ok(e)) = (&self.prepared, &self.editor) else {
            return;
        };
        let bounds = self.bounds(c.content_bounds);
        painter.with_clip(Path::rectangle(bounds), |painter| {
            painter.with_transform(
                Affine::translate(bounds.origin.x, bounds.origin.y - self.scroll_y),
                |painter| {
                    for item in &p.backgrounds {
                        painter.fill_rect(
                            item.rect,
                            item.color.unwrap_or(self.properties.style.foreground),
                        );
                    }
                    let selection = e.display_selection();
                    if let Ok(rects) = p
                        .interactive
                        .geometry
                        .selection_rects(selection.anchor, selection.focus)
                    {
                        for rect in rects {
                            painter.fill_rect(rect, self.properties.style.selection);
                        }
                    }
                    p.paint_foreground(painter, self.properties.style.foreground);
                    for object in &p.objects {
                        if selection.range().contains(&object.object.byte_index) {
                            painter.stroke(
                                Path::rectangle(object.rect),
                                self.properties.style.caret,
                                2.0,
                            );
                        }
                    }
                    if self.focused
                        && !self.properties.read_only
                        && e.preedit().is_none_or(|p| p.show_caret)
                        && let Ok(caret) = p.interactive.geometry.caret(selection.focus, 1.5)
                    {
                        painter.fill_rect(caret, self.properties.style.caret);
                    }
                },
            );
        });
    }
    fn text_input(&self, c: PaintContext) -> Option<TextInputState> {
        if !self.focused || !self.enabled() || self.properties.read_only {
            return None;
        }
        let e = self.editor.as_ref().ok()?;
        let p = self.prepared.as_ref()?;
        let caret = p
            .interactive
            .geometry
            .caret(e.display_selection().focus, 1.5)
            .ok()?;
        let bounds = self.bounds(c.content_bounds);
        if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
            return None;
        }
        // Keep the platform IME session enabled even when scrolling moves the
        // caret outside the viewport; anchor candidates to the nearest edge.
        let width = bounds.size.width.min(1.5);
        let height = bounds.size.height.min(caret.size.height.max(1.0));
        let x = (bounds.origin.x + caret.origin.x)
            .clamp(bounds.origin.x, bounds.origin.x + bounds.size.width - width);
        let y = (bounds.origin.y + caret.origin.y - self.scroll_y).clamp(
            bounds.origin.y,
            bounds.origin.y + bounds.size.height - height,
        );
        Some(TextInputState {
            generation: self.generation,
            cursor_area: Rect::new(x, y, width, height),
        })
    }

    fn event(&mut self, c: EventContext, event: &WidgetEvent) -> EventResponse {
        self.handle(c, event, &mut UnavailableClipboard)
    }
    fn event_with_services(
        &mut self,
        c: EventContext,
        event: &WidgetEvent,
        services: &mut EventServices<'_>,
    ) -> EventResponse {
        self.handle(c, event, services.clipboard)
    }
}
impl RichTextInput {
    fn handle(
        &mut self,
        c: EventContext,
        event: &WidgetEvent,
        clipboard: &mut dyn Clipboard,
    ) -> EventResponse {
        let mut r = EventResponse::default();
        let before = self.editor.as_ref().ok().map(RichEditor::state);
        let mut display_changed = false;
        match event {
            WidgetEvent::FocusChanged(f) => {
                self.focused = *f;
                if !f {
                    self.dragging = false;
                    self.generation = self.generation.wrapping_add(1);
                    if let Ok(e) = &mut self.editor {
                        display_changed = e.cancel_preedit();
                        e.break_typing_group();
                    }
                }
                r.invalidation = Invalidation::Paint;
            }
            WidgetEvent::PointerCaptureLost => self.dragging = false,
            _ => {}
        }
        let result = (|| -> Result<Option<EditRequest>, RichEditError> {
            if c.phase != EventPhase::Target || !self.enabled() {
                return Ok(None);
            }
            match event {
                WidgetEvent::Input(InputEvent::Scroll(delta)) => {
                    let y = match *delta {
                        ScrollDelta::Pixels { y, .. } => y,
                        ScrollDelta::Lines { y, .. } => y * 32.0,
                    };
                    if let Some(p) = &self.prepared {
                        self.scroll_y = (self.scroll_y - y).clamp(
                            0.0,
                            (p.interactive.layout.size.height - self.viewport.height).max(0.0),
                        );
                        self.reveal = false;
                        r.invalidation = Invalidation::Layout;
                        r.handled = true;
                    }
                }
                WidgetEvent::Input(InputEvent::PointerButton {
                    button: PointerButton::Primary,
                    pressed,
                    ..
                }) => {
                    r.handled = true;
                    if self.editor.as_ref().is_ok_and(|e| e.preedit().is_some()) {
                        return Ok(None);
                    }
                    if *pressed {
                        self.hit(c, c.modifiers.shift)?;
                        self.dragging = true;
                        r.focus = FocusRequest::Focus;
                        r.capture = CaptureRequest::Capture;
                    } else {
                        if self.dragging {
                            self.hit(c, true)?;
                        }
                        self.dragging = false;
                        r.capture = CaptureRequest::Release;
                    }
                }
                WidgetEvent::Input(InputEvent::PointerMoved(_)) if self.dragging => {
                    self.hit(c, true)?;
                    r.handled = true;
                }
                WidgetEvent::Input(InputEvent::ImeDisabled) => {
                    display_changed = self
                        .editor
                        .as_mut()
                        .map_err(|e| e.clone())?
                        .cancel_preedit();
                }
                WidgetEvent::Input(InputEvent::ImePreedit { text, cursor })
                    if self.focused && !self.properties.read_only =>
                {
                    self.editor
                        .as_mut()
                        .map_err(|e| e.clone())?
                        .set_preedit(text, *cursor)?;
                    display_changed = true;
                    self.reveal = true;
                    self.dragging = false;
                    r.capture = CaptureRequest::Release;
                    r.handled = true;
                }
                WidgetEvent::Input(InputEvent::ImeCommit(text))
                    if self.focused && !self.properties.read_only =>
                {
                    let request = self
                        .editor
                        .as_mut()
                        .map_err(|e| e.clone())?
                        .commit_preedit(text)?;
                    display_changed = true;
                    r.handled = true;
                    return Ok(request);
                }
                WidgetEvent::Input(InputEvent::Key(key)) if self.focused && key.pressed => {
                    if self.editor.as_ref().is_ok_and(|e| e.preedit().is_some()) {
                        return Ok(None);
                    }
                    return self.key(key, clipboard, &mut r);
                }
                _ => {}
            }
            Ok(None)
        })();
        match result {
            Ok(Some(request)) => {
                display_changed = true;
                self.reveal = true;
                r.actions.push(WidgetAction::new(
                    self.properties.action,
                    RichTextInputEvent::Edit(request),
                ));
            }
            Err(error) => r.actions.push(WidgetAction::new(
                self.properties.action,
                RichTextInputEvent::Rejected(error),
            )),
            _ => {}
        }
        if let Ok(e) = &self.editor {
            let state = e.state();
            if before.as_ref() != Some(&state) {
                r.actions.push(WidgetAction::new(
                    self.properties.action,
                    RichTextInputEvent::State(state),
                ));
                r.invalidation = Invalidation::Layout;
            }
        }
        if display_changed {
            self.prepared = None;
            r.invalidation = Invalidation::Layout;
        }
        r
    }
    fn key(
        &mut self,
        key: &KeyInput,
        clipboard: &mut dyn Clipboard,
        r: &mut EventResponse,
    ) -> Result<Option<EditRequest>, RichEditError> {
        let e = self.editor.as_mut().map_err(|e| e.clone())?;
        let command = (key.modifiers.control || key.modifiers.super_key) && !key.modifiers.alt;
        let word = key.modifiers.control && !key.modifiers.alt && !key.modifiers.super_key;
        let writable = !self.properties.read_only;
        if command && let Key::Character(letter) = &key.key {
            r.handled = true;
            match letter.to_ascii_lowercase().as_str() {
                "a" => e.set_selection(RichSelection {
                    anchor: RichSelection::caret(0).anchor,
                    focus: RichSelection::caret(e.document().text().len()).focus,
                })?,
                "c" | "x" => {
                    if !e.selection().range().is_empty() {
                        e.copy_to(clipboard, self.properties.clipboard_codec.as_ref())?;
                        if letter.eq_ignore_ascii_case("x") && writable {
                            return e.delete_range(e.selection().range());
                        }
                    }
                }
                "v" if writable && !key.repeat => {
                    return e.paste_from(clipboard, self.properties.clipboard_codec.as_ref());
                }
                "z" if writable => {
                    return if key.modifiers.shift {
                        e.redo()
                    } else {
                        e.undo()
                    };
                }
                "y" if writable => return e.redo(),
                "b" | "i" if writable && !key.repeat => {
                    let mut style = e.current_style();
                    if letter.eq_ignore_ascii_case("b") {
                        style.weight = Some(if style.weight.unwrap_or(400) >= 600 {
                            400
                        } else {
                            700
                        });
                    } else {
                        style.italic = Some(!style.italic.unwrap_or(false));
                    }
                    return e.format(style);
                }
                _ => r.handled = false,
            }
            return Ok(None);
        }
        let movement = match key.key {
            Key::ArrowLeft => Some(if word {
                RichMovement::Logical(Movement::PreviousWord)
            } else {
                RichMovement::Left
            }),
            Key::ArrowRight => Some(if word {
                RichMovement::Logical(Movement::NextWord)
            } else {
                RichMovement::Right
            }),
            Key::ArrowUp => Some(RichMovement::Up),
            Key::ArrowDown => Some(RichMovement::Down),
            Key::Home => Some(if command {
                RichMovement::Logical(Movement::TextStart)
            } else {
                RichMovement::LineStart
            }),
            Key::End => Some(if command {
                RichMovement::Logical(Movement::TextEnd)
            } else {
                RichMovement::LineEnd
            }),
            _ => None,
        };
        if let Some(movement) = movement {
            if let Some(p) = &self.prepared {
                e.navigate(movement, key.modifiers.shift, &p.interactive, e.version())?;
                self.reveal = true;
            }
            r.handled = true;
            return Ok(None);
        }
        if writable {
            r.handled = true;
            match key.key {
                Key::Backspace => return e.delete(false, word),
                Key::Delete => return e.delete(true, word),
                Key::Enter if !command => return e.insert("\n", EditKind::Other),
                _ if !command && !key.modifiers.alt => {
                    if let Some(text) = &key.text
                        && !text.is_empty()
                    {
                        return e.insert(text, EditKind::Typing);
                    }
                    r.handled = false;
                }
                _ => r.handled = false,
            }
        }
        Ok(None)
    }
}
