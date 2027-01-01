//! Deterministic text/layout/input setup shared by integration test targets.
use std::sync::{Arc, OnceLock};
use zui_core::api::event::{InputEvent, Key, KeyInput, Modifiers};
use zui_core::tree::{DispatchResult, Tree};
use zui_render::types::Size;

pub fn text() -> (zui_desktop::text::ParleyText, Vec<String>) {
    static FONT: OnceLock<Arc<[u8]>> = OnceLock::new();
    let mut text = zui_desktop::text::ParleyText::default();
    let families = text
        .register_font(
            FONT.get_or_init(|| {
                Arc::from(include_bytes!("../../../../assets/fonts/NotoSansSC.ttf").as_slice())
            })
            .clone(),
        )
        .unwrap();
    (text, families)
}

pub fn layout(tree: &mut Tree, text: &mut zui_desktop::text::ParleyText, size: Size) {
    tree.layout_with_text(&mut zui_desktop::layout::TaffyLayout::default(), text, size)
        .unwrap();
}

pub fn key(tree: &mut Tree, key: Key, modifiers: Modifiers) -> DispatchResult {
    let text = if let Key::Character(s) = &key {
        Some(s.clone())
    } else {
        None
    };
    tree.dispatch_input(InputEvent::Key(KeyInput {
        key,
        text,
        pressed: true,
        repeat: false,
        modifiers,
    }))
    .unwrap()
}
