use std::sync::Arc;
use zui_render::paint::RenderLimits;
use zui_render::platform::{NativeWindow, PlatformError};
use zui_render::renderer::{Presenter, RendererFactory};

/// Enabled window engines in default selection order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer {
    #[cfg(feature = "gpu")]
    VelloGpu,
    #[cfg(feature = "cpu")]
    VelloCpu,
    #[cfg(all(feature = "skia-metal", target_os = "macos"))]
    SkiaMetal,
    #[cfg(feature = "skia-opengl")]
    SkiaOpenGl,
    #[cfg(feature = "skia")]
    SkiaCpu,
}

impl Renderer {
    pub const AVAILABLE: &'static [(&'static str, Self)] = &[
        #[cfg(feature = "gpu")]
        ("gpu", Self::VelloGpu),
        #[cfg(feature = "cpu")]
        ("cpu", Self::VelloCpu),
        #[cfg(all(feature = "skia-metal", target_os = "macos"))]
        ("skia-metal", Self::SkiaMetal),
        #[cfg(feature = "skia-opengl")]
        ("skia-opengl", Self::SkiaOpenGl),
        #[cfg(feature = "skia")]
        ("skia", Self::SkiaCpu),
    ];

    /// The first compiled engine, or none for custom-only desktop builds.
    pub fn preferred() -> Option<&'static Self> {
        Self::AVAILABLE.first().map(|(_, renderer)| renderer)
    }

    pub fn from_args(
        args: &mut std::iter::Peekable<impl Iterator<Item = String>>,
    ) -> Result<Self, &'static str> {
        let Some(arg) = args.peek().filter(|v| !v.starts_with("--")) else {
            return Self::preferred()
                .copied()
                .ok_or("no built-in renderer enabled");
        };
        let &(_, renderer) = Self::AVAILABLE
            .iter()
            .find(|(name, _)| name == arg)
            .ok_or("unknown or disabled renderer")?;
        args.next();
        Ok(renderer)
    }
}

impl RendererFactory for Renderer {
    fn create(
        &self,
        _window: Arc<dyn NativeWindow>,
        _limits: RenderLimits,
    ) -> Result<Box<dyn Presenter>, PlatformError> {
        match *self {
            #[cfg(all(feature = "skia-metal", target_os = "macos"))]
            Self::SkiaMetal => zui_render_skia::Metal.create(_window, _limits),
            #[cfg(feature = "skia-opengl")]
            Self::SkiaOpenGl => zui_render_skia::OpenGl.create(_window, _limits),
            #[cfg(feature = "skia")]
            Self::SkiaCpu => {
                super::Software(|limits| Ok(zui_render_skia::SkiaRenderer::new(limits)))
                    .create(_window, _limits)
            }
            #[cfg(feature = "cpu")]
            Self::VelloCpu => Ok(Box::new(zui_render_vello::CpuPresenter::new(
                zui_desktop::window::SoftwareSurface::new(_window)?,
                _limits,
            ))),
            #[cfg(feature = "gpu")]
            Self::VelloGpu => zui_render_vello::Gpu.create(_window, _limits),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Renderer;
    #[test]
    fn backend_defaults_to_enabled_renderer_without_consuming_options() {
        let Some(&backend) = Renderer::preferred() else {
            assert!(Renderer::from_args(&mut std::iter::empty().peekable()).is_err());
            return;
        };
        #[cfg(feature = "gpu")]
        assert_eq!(backend, Renderer::VelloGpu);
        for arguments in [vec![], vec!["--smoke-ms", "1600"], vec!["--widgets"]] {
            let expected: Vec<String> = arguments.into_iter().map(String::from).collect();
            let mut args = expected.clone().into_iter().peekable();
            assert_eq!(Renderer::from_args(&mut args), Ok(backend));
            assert_eq!(args.collect::<Vec<_>>(), expected);
        }
    }

    #[test]
    fn explicit_backend_consumes_only_the_selector() {
        for &(name, backend) in Renderer::AVAILABLE {
            let mut args = [name, "--smoke-ms", "1600"]
                .map(String::from)
                .into_iter()
                .peekable();
            assert_eq!(Renderer::from_args(&mut args), Ok(backend));
            assert_eq!(args.collect::<Vec<_>>(), ["--smoke-ms", "1600"]);
        }
        let mut args = [String::from("invalid")].into_iter().peekable();
        assert!(Renderer::from_args(&mut args).is_err());
        assert_eq!(args.next().as_deref(), Some("invalid"));
    }
}
