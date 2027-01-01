use std::sync::Arc;
use zui_desktop::window::SoftwareSurface;
use zui_render::paint::Scene;
use zui_render::platform::{NativeWindow, PixelPresenter, PlatformError};
use zui_render::renderer::{Frame, OffscreenRenderer, RenderError, RenderLimits};
use zui_render::renderer::{Presentation, Presenter, RendererFactory};

/// Display the RGBA output of an offscreen engine using the desktop pixel surface.
/// The constructor receives the resource budget for each new connection.
pub struct Software<F>(pub F);

impl<F, R> RendererFactory for Software<F>
where
    F: Fn(RenderLimits) -> Result<R, RenderError>,
    R: OffscreenRenderer + 'static,
{
    fn create(
        &self,
        window: Arc<dyn NativeWindow>,
        limits: RenderLimits,
    ) -> Result<Box<dyn Presenter>, PlatformError> {
        Ok(Box::new(Pixels {
            engine: (self.0)(limits)?,
            surface: SoftwareSurface::new(window)?,
            limits,
        }))
    }
}

struct Pixels<R, S> {
    engine: R,
    surface: S,
    limits: RenderLimits,
}

impl<R: OffscreenRenderer, S: PixelPresenter> Presenter for Pixels<R, S> {
    fn present(
        &mut self,
        scene: &Scene,
        frame: Frame,
        damage: &zui_render::renderer::FrameDamage,
    ) -> Result<Presentation, RenderError> {
        if !matches!(damage, zui_render::renderer::FrameDamage::Full) {
            return Err(RenderError::InvalidTarget);
        }
        frame.validate(self.limits)?;
        scene.validate_at_scale(self.limits, frame.scale)?;
        let pixels = self.engine.render(scene, frame)?;
        if pixels.extent() != frame.extent {
            return Err(RenderError::InvalidTarget);
        }
        self.surface.present(&pixels)?;
        Ok(Presentation::Presented)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zui_render::renderer::PixelBuffer;

    struct Engine;
    impl OffscreenRenderer for Engine {
        fn render(&mut self, scene: &Scene, frame: Frame) -> Result<PixelBuffer, RenderError> {
            assert_eq!(scene.commands().len(), 1);
            assert_eq!(frame.scale, 2.0);
            let mut pixels = PixelBuffer::new(
                zui_render::types::Extent::new(2, 2),
                RenderLimits::default(),
            )?;
            pixels.pixels_mut()[..4].copy_from_slice(&[1, 2, 3, 255]);
            Ok(pixels)
        }
    }
    #[derive(Default)]
    struct Surface(usize);
    impl PixelPresenter for Surface {
        fn present(&mut self, pixels: &PixelBuffer) -> Result<(), RenderError> {
            assert_eq!(&pixels.pixels()[..4], &[1, 2, 3, 255]);
            self.0 += 1;
            Ok(())
        }
    }
    #[test]
    fn presents_only_valid_matching_output() {
        let mut adapter = Pixels {
            engine: Engine,
            surface: Surface::default(),
            limits: RenderLimits::default(),
        };
        let mut frame = Frame {
            extent: zui_render::types::Extent::new(2, 2),
            scale: 2.0,
            background: zui_render::types::Color::BLACK,
        };
        let mut scene = Scene::new();
        scene.painter().fill_rect(
            zui_render::types::Rect::new(0., 0., 1., 1.),
            frame.background,
        );
        assert_eq!(
            adapter
                .present(&scene, frame, &zui_render::renderer::FrameDamage::Full)
                .unwrap(),
            Presentation::Presented
        );
        frame.extent.width = 3;
        assert!(matches!(
            adapter.present(&scene, frame, &zui_render::renderer::FrameDamage::Full),
            Err(RenderError::InvalidTarget)
        ));
        frame.scale = 0.0;
        assert!(
            adapter
                .present(&scene, frame, &zui_render::renderer::FrameDamage::Full)
                .is_err()
        );
        assert_eq!(adapter.surface.0, 1);
    }
}
