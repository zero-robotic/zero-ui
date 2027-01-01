//! Desktop OpenGL presentation into the native double-buffered window.
use crate::SkiaRenderer;
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextApi, ContextAttributesBuilder, GlProfile, PossiblyCurrentContext, Version},
    display::{Display, DisplayApiPreference},
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, WindowSurface},
};
use skia_safe::{
    ColorType,
    gpu::{self, DirectContext, SurfaceOrigin, gl},
};
use std::{ffi::CString, num::NonZeroU32, sync::Arc};
use zui_render::paint::Scene;
use zui_render::platform::{NativeWindow, PlatformError};
use zui_render::renderer::{Frame, RenderError};
use zui_render::renderer::{
    OffscreenRenderer, PixelBuffer, Presentation, Presenter, RenderLimits, RendererFactory,
};
use zui_render::types::Extent;

pub struct OpenGl;

struct GlPresenter {
    renderer: SkiaRenderer,
    // Release Skia resources while the GL context and native window are still alive.
    skia: DirectContext,
    context: PossiblyCurrentContext,
    surface: Surface<WindowSurface>,
    samples: usize,
    stencil: usize,
    extent: Extent,
    _window: Arc<dyn NativeWindow>,
}

impl RendererFactory for OpenGl {
    fn create(
        &self,
        window: Arc<dyn NativeWindow>,
        limits: RenderLimits,
    ) -> Result<Box<dyn Presenter>, PlatformError> {
        Ok(Box::new(Self::connect(window, limits)?))
    }
}

impl OpenGl {
    /// Connect once for window presentation and optional GPU pixel readback.
    pub fn connect(
        window: Arc<dyn NativeWindow>,
        limits: RenderLimits,
    ) -> Result<impl Presenter + OffscreenRenderer, PlatformError> {
        #[cfg(target_os = "macos")]
        objc2::MainThreadMarker::new().ok_or_else(|| {
            RenderError::backend("OpenGL window creation requires the main thread")
        })?;
        let raw = window
            .window_handle()
            .map_err(RenderError::backend)?
            .as_raw();
        let display = window
            .display_handle()
            .map_err(RenderError::backend)?
            .as_raw();
        #[cfg(target_os = "macos")]
        let api = DisplayApiPreference::Cgl;
        #[cfg(target_os = "windows")]
        let api = DisplayApiPreference::Wgl(Some(raw));
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let api = DisplayApiPreference::Egl;
        // SAFETY: the presenter owns the window until after the display, context and surface are dropped.
        let display = unsafe { Display::new(display, api) }.map_err(RenderError::backend)?;
        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(8)
            .with_stencil_size(8)
            .compatible_with_native_window(raw)
            .build();
        // SAFETY: the template's native window comes from this display.
        let config = unsafe { display.find_configs(template) }
            .map_err(RenderError::backend)?
            .min_by_key(|config| config.num_samples())
            .ok_or_else(|| RenderError::backend("no compatible OpenGL pixel format"))?;
        let attributes = ContextAttributesBuilder::new()
            .with_profile(GlProfile::Core)
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .build(Some(raw));
        let extent = window.metrics().extent;
        let surface_attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(
            raw,
            dimension(extent.width),
            dimension(extent.height),
        );
        // SAFETY: both handles are live and the configuration belongs to the same display.
        let context = unsafe { display.create_context(&config, &attributes) }
            .map_err(RenderError::backend)?;
        let surface = unsafe { display.create_window_surface(&config, &surface_attrs) }
            .map_err(RenderError::backend)?;
        let context = context
            .make_current(&surface)
            .map_err(RenderError::backend)?;
        let interface = gl::Interface::new_load_with(|name| {
            if name == "eglGetCurrentDisplay" {
                return std::ptr::null();
            }
            CString::new(name).map_or(std::ptr::null(), |name| display.get_proc_address(&name))
        })
        .ok_or_else(|| RenderError::backend("Skia OpenGL interface unavailable"))?;
        let skia = gpu::direct_contexts::make_gl(interface, None)
            .ok_or_else(|| RenderError::backend("Skia OpenGL context creation failed"))?;
        Ok(GlPresenter {
            renderer: SkiaRenderer::new(limits),
            skia,
            context,
            surface,
            samples: config.num_samples() as usize,
            stencil: config.stencil_size() as usize,
            extent,
            _window: window,
        })
    }
}

fn dimension(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap_or(NonZeroU32::MIN)
}

impl Drop for GlPresenter {
    fn drop(&mut self) {
        if self.context.make_current(&self.surface).is_err() {
            self.skia.abandon();
        }
    }
}

impl Presenter for GlPresenter {
    fn present(
        &mut self,
        scene: &Scene,
        frame: Frame,
        damage: &zui_render::renderer::FrameDamage,
    ) -> Result<Presentation, RenderError> {
        if !matches!(damage, zui_render::renderer::FrameDamage::Full) {
            return Err(RenderError::InvalidTarget);
        }
        // Embedded GL views can temporarily bind a different context on this thread.
        self.context
            .make_current(&self.surface)
            .map_err(RenderError::backend)?;
        let size = self.renderer.dimensions(&mut self.skia, scene, frame)?;
        if self.extent != frame.extent {
            self.surface.resize(
                &self.context,
                dimension(frame.extent.width),
                dimension(frame.extent.height),
            );
            self.extent = frame.extent;
        }
        let framebuffer = gl::FramebufferInfo {
            fboid: 0,
            format: gl::Format::RGBA8.into(),
            ..Default::default()
        };
        let target =
            gpu::backend_render_targets::make_gl(size, self.samples, self.stencil, framebuffer);
        self.renderer.submit(
            &mut self.skia,
            &target,
            SurfaceOrigin::BottomLeft,
            ColorType::RGBA8888,
            scene,
            frame,
        )?;
        self.surface
            .swap_buffers(&self.context)
            .map_err(RenderError::backend)?;
        Ok(Presentation::Presented)
    }
}

impl OffscreenRenderer for GlPresenter {
    fn render(&mut self, scene: &Scene, frame: Frame) -> Result<PixelBuffer, RenderError> {
        self.context
            .make_current(&self.surface)
            .map_err(RenderError::backend)?;
        self.renderer.readback(&mut self.skia, scene, frame)
    }
}
