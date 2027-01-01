use std::sync::Arc;

/// Use the bundled font for deterministic previews without system font I/O.
pub(crate) fn text()
-> Result<(zui_desktop::text::ParleyText, Vec<String>), zui_core::api::text::TextError> {
    let mut text = zui_desktop::text::ParleyText::default();
    let families = text.register_font(Arc::from(
        include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
    ))?;
    Ok((text, families))
}
