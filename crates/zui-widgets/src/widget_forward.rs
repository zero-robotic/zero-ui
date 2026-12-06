//! Delegation for wrappers that only customize actions or other widget behavior.

// Forward only these methods. Input, lifecycle and timed behavior stay with
// each wrapper, including any Widget defaults it currently relies on.
macro_rules! forward_widget_basics {
    ($field:tt) => {
        fn enabled(&self) -> bool {
            self.$field.enabled()
        }
        fn focusable(&self) -> bool {
            self.$field.focusable()
        }
        fn measure(
            &mut self,
            context: zui_api::widget::MeasureContext,
        ) -> Result<zui_types::Size, zui_api::layout::LayoutError> {
            self.$field.measure(context)
        }
        fn prepare(
            &mut self,
            context: zui_api::widget::PrepareContext,
        ) -> Result<(), zui_api::layout::LayoutError> {
            self.$field.prepare(context)
        }
        fn paint(
            &self,
            context: zui_api::widget::PaintContext,
            painter: &mut zui_paint::Painter<'_>,
        ) {
            self.$field.paint(context, painter)
        }
    };
}
pub(crate) use forward_widget_basics;
