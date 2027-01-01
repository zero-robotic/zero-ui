//! Shared control descriptions. EditField owns the route and the source of truth.
use crate::{
    api::{
        action::{ActionId, EditField, FieldEditor, ValueView},
        view::View,
    },
    theme::{Theme, TypeRole},
    widgets::*,
};
use std::convert::Infallible;

#[derive(Clone, Copy)]
pub struct Controls<'a> {
    pub(super) theme: &'a Theme,
    pub(super) families: &'a [String],
    pub(super) disabled: bool,
}

impl<'a> Controls<'a> {
    pub fn new(theme: &'a Theme, families: &'a [String]) -> Self {
        Self {
            theme,
            families,
            disabled: false,
        }
    }
    pub fn theme(&self) -> &'a Theme {
        self.theme
    }
    pub fn font_families(&self) -> &'a [String] {
        self.families
    }

    /// Apply the same disabled state to a group of editors.
    pub fn disabled(&self, disabled: bool) -> Self {
        Self {
            disabled: self.disabled || disabled,
            ..*self
        }
    }
    pub fn heading(&self, text: impl Into<String>) -> View {
        self.label(text, TypeRole::Heading)
    }
    pub fn text(&self, text: impl Into<String>) -> View {
        self.label(text, TypeRole::Body)
    }
    pub fn label(&self, text: impl Into<String>, role: TypeRole) -> View {
        View::new(TextView::themed(
            self.theme,
            text,
            self.families.to_vec(),
            role,
        ))
    }
    #[track_caller]
    pub fn slider(&self, field: &impl EditField<Value = f64>, range: NumericRange) -> View {
        field.editor(|value, id| {
            let mut spec = SliderView::themed(self.theme, range, value, id);
            spec.disabled = self.disabled;
            spec
        })
    }
    #[track_caller]
    pub fn number_input(&self, field: &impl EditField<Value = f64>, range: NumericRange) -> View {
        field.editor(|value, id| {
            let mut spec =
                NumberInputView::themed(self.theme, value, range, self.families.to_vec(), id);
            spec.editor.disabled = self.disabled;
            if [range.min(), range.max(), range.step()]
                .iter()
                .all(|v| v.fract() == 0.)
                && value.fract() == 0.
            {
                spec.precision = 0;
            }
            spec
        })
    }
    #[track_caller]
    pub fn text_input(
        &self,
        field: &impl EditField<Value = String>,
        placeholder: impl Into<String>,
    ) -> View {
        field.editor(|value, id| self.input_spec(value, placeholder, id))
    }
    pub(super) fn input_spec(
        &self,
        value: String,
        placeholder: impl Into<String>,
        id: ActionId,
    ) -> TextInputView {
        let mut spec = TextInputView::themed(self.theme, value, self.families.to_vec(), id);
        spec.disabled = self.disabled;
        spec.placeholder = placeholder.into();
        spec
    }
    #[track_caller]
    pub fn switch(&self, field: &impl EditField<Value = bool>) -> View {
        field.editor(|value, id| {
            let mut spec = SwitchView::themed(self.theme, value, id);
            spec.disabled = self.disabled;
            spec
        })
    }
    #[track_caller]
    pub fn checkbox(&self, label: impl Into<String>, field: &impl EditField<Value = bool>) -> View {
        field.editor(|value, id| {
            let mut spec = CheckBoxView::themed(
                self.theme,
                label,
                self.families.to_vec(),
                CheckState::encode(value),
                id,
            );
            spec.disabled = self.disabled;
            Projected(spec)
        })
    }
    #[track_caller]
    pub fn toggle(&self, label: impl Into<String>, field: &impl EditField<Value = bool>) -> View {
        field.editor(|value, id| {
            let mut spec =
                ToggleButtonView::themed(self.theme, label, self.families.to_vec(), value, id);
            spec.disabled = self.disabled;
            spec
        })
    }
    /// Use the same stable business IDs for lists, segments and tabs.
    #[track_caller]
    pub fn segmented(
        &self,
        field: &impl EditField<Value = u64>,
        choices: &[(u64, impl AsRef<str>)],
    ) -> View {
        field.editor(|value, id| {
            let options = choices
                .iter()
                .map(|(k, label)| SegmentOption::new(SegmentId(*k), label.as_ref()))
                .collect();
            let mut spec = SegmentedControlView::themed(
                self.theme,
                options,
                self.families.to_vec(),
                Some(SegmentId(value)),
                id,
            );
            spec.disabled = self.disabled;
            Projected(spec)
        })
    }

    #[track_caller]
    pub fn list(
        &self,
        field: &impl EditField<Value = u64>,
        choices: &[(u64, impl AsRef<str>)],
    ) -> View {
        field.editor(|value, id| {
            let items = choices
                .iter()
                .map(|(k, label)| ListItem::new(ListItemId(*k), label.as_ref()))
                .collect();
            let mut spec = ListBoxView::themed(
                self.theme,
                items,
                self.families.to_vec(),
                Some(ListItemId(value)),
                id,
            );
            spec.disabled = self.disabled;
            Projected(spec)
        })
    }

    #[track_caller]
    pub fn tabs(
        &self,
        field: &impl EditField<Value = u64>,
        choices: &[(u64, impl AsRef<str>)],
        select: impl FnOnce(u64) -> Option<TabId>,
        content: impl FnOnce(u64) -> View,
    ) -> Result<View, TabsError> {
        field.try_editor(|value, id| {
            let selected = select(value);
            let options = choices
                .iter()
                .map(|(k, label)| TabOption::new(TabId(*k), label.as_ref()))
                .collect();
            let mut spec =
                TabsView::themed(self.theme, options, self.families.to_vec(), selected, id);
            spec.disabled = self.disabled;
            // Validate before building content so failed tabs register no child routes.
            TabEditor(spec.build(|selected| content(selected.0)))
        })
    }
}

// Editors with a simpler application value still use ValueView's change filter.
trait Projection {
    type Model: Clone + PartialEq + 'static;
    fn encode(value: Self::Model) -> Self;
    fn decode(self) -> Option<Self::Model>;
}
impl Projection for CheckState {
    type Model = bool;
    fn encode(value: bool) -> Self {
        if value {
            Self::Checked
        } else {
            Self::Unchecked
        }
    }
    fn decode(self) -> Option<bool> {
        match self {
            Self::Checked => Some(true),
            Self::Unchecked => Some(false),
            Self::Mixed => None,
        }
    }
}
impl Projection for Option<SegmentId> {
    type Model = u64;
    fn encode(value: u64) -> Self {
        Some(SegmentId(value))
    }
    fn decode(self) -> Option<u64> {
        self.map(|id| id.0)
    }
}
impl Projection for Option<ListItemId> {
    type Model = u64;
    fn encode(value: u64) -> Self {
        Some(ListItemId(value))
    }
    fn decode(self) -> Option<u64> {
        self.map(|id| id.0)
    }
}
struct Projected<C>(C);
impl<C: ValueView> FieldEditor for Projected<C>
where
    C::Value: Projection,
{
    type Value = <C::Value as Projection>::Model;
    type Change = C::Action;
    type Error = Infallible;
    fn build_for(self, value: Self::Value, action: ActionId) -> Result<View, Infallible> {
        self.0.build_for(C::Value::encode(value), action)
    }
    fn value_from(change: &C::Action) -> Option<Self::Value> {
        C::requested_value(change).and_then(Projection::decode)
    }
}

// Content may borrow the current Ui, so build it inside FieldEditor::describe.
struct TabEditor(Result<View, TabsError>);
impl FieldEditor for TabEditor {
    type Value = u64;
    type Change = TabChanged;
    type Error = TabsError;
    fn build_for(self, _: u64, _: ActionId) -> Result<View, TabsError> {
        self.0
    }
    fn value_from(change: &TabChanged) -> Option<u64> {
        Some(change.selected.0)
    }
}

impl Controls<'_> {
    #[track_caller]
    pub fn time_picker(&self, field: &impl EditField<Value = Time>) -> Result<View, DateError> {
        field.try_editor(|value, id| {
            let mut spec = TimePickerView::themed(self.theme, value, self.families.to_vec(), id);
            spec.editor.disabled = self.disabled;
            spec
        })
    }
    #[track_caller]
    pub fn color_picker(&self, field: &impl EditField<Value = crate::types::Color>) -> View {
        field.editor(|value, id| {
            let mut spec = ColorPickerView::themed(self.theme, value, self.families.to_vec(), id);
            spec.disabled = self.disabled;
            spec
        })
    }
    #[track_caller]
    pub fn text_area(
        &self,
        field: &impl EditField<Value = String>,
        lines: u16,
        revision: u64,
    ) -> View {
        field.editor(|value, id| {
            let mut spec = TextAreaView::themed(self.theme, value, self.families.to_vec(), id);
            spec.editor.disabled = self.disabled;
            spec.editor.revision = revision;
            spec.visible_lines = lines.max(1);
            spec
        })
    }
    #[track_caller]
    pub fn stepper(
        &self,
        field: &impl EditField<Value = f64>,
        range: NumericRange,
    ) -> Result<View, InvalidStepperValue> {
        field.try_editor(|value, id| {
            let mut spec =
                StepperView::themed(self.theme, self.families.to_vec(), value, range, id);
            spec.disabled = self.disabled;
            spec
        })
    }
}
