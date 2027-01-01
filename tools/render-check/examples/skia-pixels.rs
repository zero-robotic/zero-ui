//! Native contexts require a main-thread event loop. Run once per engine.
#[path = "../tests/support/effects.rs"]
mod effects;
use std::{sync::Arc, time::Duration};
use zui_render::platform::*;

struct Check(String);
impl WindowHandler for Check {
    fn connected(&mut self, window: Arc<dyn NativeWindow>) -> Result<(), PlatformError> {
        match self.0.as_str() {
            #[cfg(target_os = "macos")]
            "metal" => effects::check(&mut zui_render_skia::Metal::connect(
                window,
                Default::default(),
            )?),
            "opengl" => effects::check(&mut zui_render_skia::OpenGl::connect(
                window,
                Default::default(),
            )?),
            _ => {
                return Err(PlatformError::Unsupported(
                    "expected opengl or metal (macOS)",
                ));
            }
        }
        println!("{} pixel checks passed", self.0);
        Ok(())
    }
    fn event(
        &mut self,
        _: WindowEvent,
        _: WindowMetrics,
        _: Duration,
    ) -> Result<WindowAction, PlatformError> {
        Ok(WindowAction::exit())
    }
}
fn main() -> Result<(), PlatformError> {
    zui_desktop::window::run(
        Default::default(),
        Check(std::env::args().nth(1).unwrap_or_default()),
    )?;
    Ok(())
}
