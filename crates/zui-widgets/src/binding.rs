//! Typed primary action/value contracts. No state runtime dependency.
use crate::{
    ButtonActivated, ButtonView, CheckBoxView, CheckChanged, CheckState, NumberChanged,
    NumberInputView, SliderChanged, SliderView,
};
use zui_core::api::action::{ActionId, ActionView, ValueView};

impl ActionView for ButtonView {
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
    type Action = ButtonActivated;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
}
impl ActionView for SliderView {
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
    type Action = SliderChanged;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
}
impl ValueView for SliderView {
    type Value = f64;
    fn set_value(&mut self, value: f64) {
        self.value = value;
    }
    fn requested_value(action: &SliderChanged) -> Option<f64> {
        Some(action.value)
    }
}
impl ActionView for NumberInputView {
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
    type Action = NumberChanged;
    fn set_action(&mut self, action: ActionId) {
        self.editor.action = action;
    }
}
impl ValueView for NumberInputView {
    type Value = f64;
    fn set_value(&mut self, value: f64) {
        self.value = value;
    }
    fn requested_value(action: &NumberChanged) -> Option<f64> {
        Some(action.value)
    }
}
impl ActionView for CheckBoxView {
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
    type Action = CheckChanged;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
}
impl ValueView for CheckBoxView {
    type Value = CheckState;
    fn set_value(&mut self, value: CheckState) {
        self.state = value;
    }
    fn requested_value(action: &CheckChanged) -> Option<CheckState> {
        Some(action.state)
    }
}

impl ActionView for crate::SwitchView {
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
    type Action = crate::SwitchChanged;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
}
impl ValueView for crate::SwitchView {
    type Value = bool;
    fn set_value(&mut self, value: bool) {
        self.checked = value;
    }
    fn requested_value(action: &Self::Action) -> Option<bool> {
        Some(action.checked)
    }
}
impl ActionView for crate::ToggleButtonView {
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
    type Action = crate::ToggleChanged;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
}
impl ValueView for crate::ToggleButtonView {
    type Value = bool;
    fn set_value(&mut self, value: bool) {
        self.selected = value;
    }
    fn requested_value(action: &Self::Action) -> Option<bool> {
        Some(action.selected)
    }
}
impl ActionView for crate::RadioGroupView {
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
    type Action = crate::RadioChanged;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
}
impl ValueView for crate::RadioGroupView {
    type Value = Option<crate::RadioOptionId>;
    fn set_value(&mut self, value: Self::Value) {
        self.selected = value;
    }
    fn requested_value(action: &Self::Action) -> Option<Self::Value> {
        Some(Some(action.selected))
    }
}
impl ActionView for crate::TextInputView {
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
    type Action = crate::TextInputEvent;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
}
impl ValueView for crate::TextInputView {
    type Value = alloc::string::String;
    fn set_value(&mut self, value: Self::Value) {
        self.text = value;
    }
    fn requested_value(action: &Self::Action) -> Option<Self::Value> {
        match action {
            crate::TextInputEvent::Changed(text) => Some(text.clone()),
            _ => None,
        }
    }
}

impl ActionView for crate::TextAreaView {
    type Action = crate::TextInputEvent;
    fn set_action(&mut self, action: ActionId) {
        self.editor.action = action;
    }
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
}
impl ValueView for crate::TextAreaView {
    type Value = alloc::string::String;
    fn set_value(&mut self, value: Self::Value) {
        self.editor.set_value(value);
    }
    fn requested_value(action: &Self::Action) -> Option<Self::Value> {
        crate::TextInputView::requested_value(action)
    }
}

impl ActionView for crate::RichTextInputView {
    type Action = crate::RichTextInputEvent;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
}

impl ActionView for crate::HsvPickerView {
    type Action = crate::HsvChanged;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
}

impl ActionView for crate::SegmentedControlView {
    type Action = crate::SegmentChanged;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
}
impl ValueView for crate::SegmentedControlView {
    type Value = Option<crate::SegmentId>;
    fn set_value(&mut self, value: Self::Value) {
        self.selected = value;
    }
    fn requested_value(action: &Self::Action) -> Option<Self::Value> {
        Some(Some(action.selected))
    }
}

impl ActionView for crate::ListBoxView {
    type Action = crate::ListSelectionChanged;
    fn set_action(&mut self, action: ActionId) {
        self.action = action;
    }
    fn into_view(self) -> zui_core::api::view::View {
        zui_core::api::view::View::new(self)
    }
}
impl ValueView for crate::ListBoxView {
    type Value = Option<crate::ListItemId>;
    fn set_value(&mut self, value: Self::Value) {
        self.selected = value;
    }
    fn requested_value(action: &Self::Action) -> Option<Self::Value> {
        Some(Some(action.selected))
    }
}

impl zui_core::api::action::FieldEditor for crate::StepperView {
    type Value = f64;
    type Error = crate::InvalidStepperValue;
    type Change = crate::StepperChanged;

    fn build_for(
        mut self,
        value: f64,
        action: ActionId,
    ) -> Result<zui_core::api::view::View, Self::Error> {
        self.value = value;
        self.action = action;
        self.build()
    }

    fn value_from(change: &Self::Change) -> Option<f64> {
        Some(change.value)
    }
}

impl ActionView for crate::ColorPickerView {
    type Action = crate::ColorChanged;
    fn set_action(&mut self, id: ActionId) {
        self.action = id;
    }
    fn into_view(self) -> zui_core::api::view::View {
        self.build()
    }
}
impl ValueView for crate::ColorPickerView {
    type Value = zui_render::types::Color;
    fn set_value(&mut self, value: Self::Value) {
        self.color = value;
    }
    fn requested_value(action: &Self::Action) -> Option<Self::Value> {
        Some(action.color)
    }
}

impl zui_core::api::action::FieldEditor for crate::TimePickerView {
    type Value = crate::Time;
    type Change = crate::TimeChanged;
    type Error = crate::DateError;
    fn build_for(
        mut self,
        value: Self::Value,
        id: ActionId,
    ) -> Result<zui_core::api::view::View, Self::Error> {
        self.time = value;
        self.editor.action = id;
        self.build()
    }
    fn value_from(change: &Self::Change) -> Option<Self::Value> {
        Some(change.time)
    }
}
