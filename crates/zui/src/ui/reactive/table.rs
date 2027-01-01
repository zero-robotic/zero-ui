//! Keep selection, sort order and column widths local. Only accepted cell
//! changes write back to the row source, always by stable row and column ID.
use super::{Bound, FieldSource, Region, ViewAction};
use crate::app::reactive::{Emitter, Signal};
use crate::{api::action::EditField, widgets::*};
use std::collections::{BTreeMap, BTreeSet};

type Validator = dyn Fn(CellAddress, &str) -> Result<(), String>;

pub struct TableEditor<M, S: Clone + FieldSource> {
    field: Bound<M, S>,
    columns: Vec<TableColumn>,
    editable: BTreeSet<TableColumnId>,
    select: Emitter<M, TableRowId>,
    validate: Option<Box<Validator>>,
}

#[derive(Clone, PartialEq)]
struct State {
    columns: Vec<TableColumn>,
    selected: Option<TableRowId>,
    sort: Option<TableSort>,
    errors: BTreeMap<CellAddress, String>,
}
impl State {
    fn index(&self, id: TableColumnId) -> Option<usize> {
        self.columns.iter().position(|c| c.id == id)
    }
}
impl<M: 'static> super::ReactiveUi<'_, M> {
    pub fn table<S: Clone + FieldSource<Value = Vec<TableRow>>>(
        &self,
        rows: &S,
        columns: impl IntoIterator<Item = TableColumn>,
    ) -> TableEditor<M, S> {
        TableEditor {
            field: self.bound(rows),
            columns: columns.into_iter().collect(),
            editable: Default::default(),
            select: self.emitter(),
            validate: None,
        }
    }
}
impl<M: 'static, S: Clone + FieldSource<Value = Vec<TableRow>>> TableEditor<M, S> {
    pub fn editable(mut self, id: TableColumnId) -> Self {
        self.editable.insert(id);
        self
    }
    pub fn selected(&self) -> Signal<M, TableRowId> {
        self.select.signal()
    }
    pub fn on_select(self, handler: impl Fn(&mut M, TableRowId) + 'static) -> Self {
        self.selected()
            .connect(self.field.binding.events().scope().clone(), handler);
        self
    }
    pub fn validate(
        mut self,
        handler: impl Fn(CellAddress, &str) -> Result<(), String> + 'static,
    ) -> Self {
        self.validate = Some(Box::new(handler));
        self
    }
    pub fn build(self) -> Region {
        let Self {
            field,
            columns,
            editable,
            select,
            validate,
        } = self;
        let events = field.binding.events();
        let state = events.scope().property(State {
            columns,
            selected: None,
            sort: None,
            errors: Default::default(),
        });
        let editor = field.binding.clone();
        let edit = state.clone();
        let allowed = editable.clone();
        let route = events.on(move |model, event: &DataGridEvent| {
            let mut state = edit.get();
            match event {
                DataGridEvent::Selected(id) => {
                    state.selected = Some(*id);
                    select.emit(model, *id);
                }
                DataGridEvent::SortRequested(sort) => state.sort = Some(*sort),
                DataGridEvent::ColumnResized { column, width } => {
                    if let Some(i) = state.index(*column) {
                        state.columns[i].width = width.clamp(32., 4096.);
                    }
                }
                DataGridEvent::EditCancelled { cell } => {
                    state.errors.remove(cell);
                }
                DataGridEvent::CellEdited { cell, value } => {
                    let mut rows = editor.value();
                    if allowed.contains(&cell.column)
                        && let Some(i) = state.index(cell.column)
                        && let Some(row) = rows.iter_mut().find(|r| r.id == cell.row && !r.disabled)
                        && let Some(text) = row.cells.get_mut(i)
                    {
                        if let Some(check) = &validate
                            && let Err(error) = check(*cell, value)
                        {
                            state.errors.insert(*cell, error);
                        } else {
                            state.errors.remove(cell);
                            text.clone_from(value);
                            editor.edit(model, rows);
                        }
                    }
                }
            }
            let _ = edit.set(state);
            ViewAction::default()
        });
        let source = field.source().clone();
        field.style.region(move |ui| {
            let mut rows = source.read();
            let state = state.get();
            if let Some(sort) = state.sort
                && let Some(i) = state.index(sort.column)
            {
                rows.sort_by(|a, b| {
                    let order = a.cells.get(i).cmp(&b.cells.get(i));
                    if sort.direction == SortDirection::Descending {
                        order.reverse()
                    } else {
                        order
                    }
                });
            }
            let mut table = TableView::themed(
                ui.theme,
                state.columns,
                rows,
                ui.families.to_vec(),
                route.id(),
            );
            table.disabled = ui.disabled;
            table.sort = state.sort;
            table.selected = state
                .selected
                .filter(|id| table.rows.iter().any(|r| r.id == *id));
            let mut grid = DataGridView::new(table);
            grid.editable_columns = editable.clone();
            grid.cell_errors = state
                .errors
                .into_iter()
                .filter(|(addr, _)| grid.table.rows.iter().any(|r| r.id == addr.row))
                .collect();
            grid.build().unwrap_or_else(|e| ui.text(e.to_string()))
        })
    }
}
