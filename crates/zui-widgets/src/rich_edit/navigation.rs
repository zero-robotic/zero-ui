use super::*;
use crate::edit::{Movement, Selection, TextBuffer};
use zui_render::types::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RichMovement {
    Logical(Movement),
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
}
impl RichEditor {
    /// Logical movement/deletion reuses the same Unicode rules as TextInput.
    fn logical_destination(
        &self,
        movement: Movement,
        extend: bool,
    ) -> Result<RichSelection, RichEditError> {
        let mut buffer = TextBuffer::new(self.document.text(), self.limits)
            .map_err(|_| RichEditError::BudgetExceeded)?;
        buffer
            .set_selection(Selection {
                anchor: self.selection.anchor.byte_index,
                focus: self.selection.focus.byte_index,
            })
            .map_err(|_| RichEditError::InvalidSelection)?;
        buffer.move_cursor(movement, extend);
        let selected = buffer.selection();
        Ok(RichSelection {
            anchor: RichSelection::caret(selected.anchor).anchor,
            focus: RichSelection::caret(selected.focus).focus,
        })
    }
    pub fn delete(
        &mut self,
        forward: bool,
        word: bool,
    ) -> Result<Option<EditRequest>, RichEditError> {
        let mut range = self.selection.range();
        if range.is_empty() {
            let movement = match (forward, word) {
                (false, false) => Movement::PreviousGrapheme,
                (true, false) => Movement::NextGrapheme,
                (false, true) => Movement::PreviousWord,
                (true, true) => Movement::NextWord,
            };
            range = self.logical_destination(movement, true)?.range();
        }
        self.delete_range(range)
    }
    /// Layout must belong to this exact document and width. Passing its document
    /// version prevents using geometry retained before a committed edit.
    pub fn navigate(
        &mut self,
        movement: RichMovement,
        extend: bool,
        layout: &InteractiveTextLayout,
        version: u64,
    ) -> Result<(), RichEditError> {
        if self.preedit.is_some() {
            return Err(RichEditError::Composing);
        }
        if version != self.version {
            return Err(RichEditError::StaleAcknowledgement);
        }
        if let RichMovement::Logical(movement) = movement {
            return self.set_selection(self.logical_destination(movement, extend)?);
        }
        let geometry = &layout.geometry;
        let focus = self.selection.focus;
        let caret = geometry.caret(focus, 0.0)?;
        let vertical = matches!(movement, RichMovement::Up | RichMovement::Down);
        let preferred_x = if vertical {
            Some(self.preferred_x.unwrap_or(caret.origin.x))
        } else {
            None
        };
        let destination = match movement {
            RichMovement::Left | RichMovement::Right => {
                let right = movement == RichMovement::Right;
                if !extend && !self.selection.range().is_empty() {
                    let a = geometry.caret(self.selection.anchor, 0.0)?.origin;
                    let f = caret.origin;
                    if (right && (a.y, a.x) > (f.y, f.x)) || (!right && (a.y, a.x) < (f.y, f.x)) {
                        self.selection.anchor
                    } else {
                        focus
                    }
                } else {
                    geometry.move_visual(
                        focus,
                        if right {
                            VisualDirection::Right
                        } else {
                            VisualDirection::Left
                        },
                    )?
                }
            }
            RichMovement::LineStart | RichMovement::LineEnd => geometry.cursor_at(Point::new(
                if movement == RichMovement::LineStart {
                    0.0
                } else {
                    layout.layout.size.width + 1.0
                },
                caret.origin.y + caret.size.height / 2.0,
            ))?,
            RichMovement::Up | RichMovement::Down => {
                // Probe just across this line's edge, then the target line's center.
                // Unlike a fixed line-height step this handles mixed-size lines.
                let y = if movement == RichMovement::Up {
                    caret.origin.y - 0.01
                } else {
                    caret.origin.y + caret.size.height + 0.01
                };
                let adjacent = geometry.cursor_at(Point::new(preferred_x.unwrap(), y))?;
                let line = geometry.caret(adjacent, 0.0)?;
                geometry.cursor_at(Point::new(
                    preferred_x.unwrap(),
                    line.origin.y + line.size.height / 2.0,
                ))?
            }
            RichMovement::Logical(_) => unreachable!(),
        };
        self.set_selection(RichSelection {
            anchor: if extend {
                self.selection.anchor
            } else {
                destination
            },
            focus: destination,
        })?;
        self.preferred_x = preferred_x;
        Ok(())
    }
    /// Hit and drag selection use the same shaped result as painting. Custom
    /// source projections may correct the returned selection before set_selection.
    pub fn selection_at(
        &self,
        point: Point,
        extend: bool,
        layout: &InteractiveTextLayout,
        version: u64,
    ) -> Result<RichSelection, RichEditError> {
        if version != self.version {
            return Err(RichEditError::StaleAcknowledgement);
        }
        let focus = layout.geometry.cursor_at(point)?;
        Ok(RichSelection {
            anchor: if extend { self.selection.anchor } else { focus },
            focus,
        })
    }
}
