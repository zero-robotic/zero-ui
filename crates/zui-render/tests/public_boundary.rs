#[test]
fn facade_does_not_reexport_concrete_renderer_details() {
    let source = include_str!("../src/lib.rs");

    for forbidden in [
        "pub use zui_render_api::*",
        "pub use zui_render_wgpu",
        "pub enum RendererKind",
        "pub struct Wgpu",
        "pub struct HeadlessRenderer",
        "pub struct HeadlessFrame",
    ] {
        assert!(
            !source.contains(forbidden),
            "zui-render facade leaked forbidden public API: {forbidden}"
        );
    }
}

#[test]
fn backend_spi_is_not_reexported_by_the_facade() {
    let source = include_str!("../src/lib.rs");
    assert!(!source.contains("zui_render_api::spi"));
    assert!(!source.contains("pub mod spi"));
}
