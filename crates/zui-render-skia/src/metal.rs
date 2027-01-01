//! Skia Ganesh on the CAMetalLayer belonging to the connected AppKit view.
use crate::SkiaRenderer;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_core_foundation::CGSize;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable,
    MTLPixelFormat, MTLTexture,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use raw_window_handle::RawWindowHandle;
use skia_safe::{
    ColorType,
    gpu::{self, DirectContext, SurfaceOrigin, mtl},
};
use std::sync::Arc;
use zui_render::paint::Scene;
use zui_render::platform::{NativeWindow, PlatformError};
use zui_render::renderer::{Frame, RenderError};
use zui_render::renderer::{
    OffscreenRenderer, PixelBuffer, Presentation, Presenter, RenderLimits, RendererFactory,
};

pub struct Metal;

struct MetalPresenter {
    renderer: SkiaRenderer,
    context: DirectContext,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    layer: Retained<CAMetalLayer>,
    owns_layer: bool,
    _window: Arc<dyn NativeWindow>,
}

impl RendererFactory for Metal {
    fn create(
        &self,
        window: Arc<dyn NativeWindow>,
        limits: RenderLimits,
    ) -> Result<Box<dyn Presenter>, PlatformError> {
        Ok(Box::new(Self::connect(window, limits)?))
    }
}

impl Metal {
    /// Connect once for window presentation and optional GPU pixel readback.
    pub fn connect(
        window: Arc<dyn NativeWindow>,
        limits: RenderLimits,
    ) -> Result<impl Presenter + OffscreenRenderer, PlatformError> {
        MainThreadMarker::new().ok_or_else(|| {
            RenderError::backend("Metal window creation requires the main thread")
        })?;
        let RawWindowHandle::AppKit(view) = window
            .window_handle()
            .map_err(RenderError::backend)?
            .as_raw()
        else {
            return Err(PlatformError::Unsupported(
                "Metal requires an AppKit window",
            ));
        };
        let device = MTLCreateSystemDefaultDevice()
            .ok_or_else(|| RenderError::backend("no Metal device"))?;
        let queue = device
            .newCommandQueue()
            .ok_or_else(|| RenderError::backend("could not create Metal queue"))?;
        // SAFETY: the queue belongs to this device. Skia retains both native objects.
        let native = unsafe {
            mtl::BackendContext::new(
                Retained::as_ptr(&device) as mtl::Handle,
                Retained::as_ptr(&queue) as mtl::Handle,
            )
        };
        let context = gpu::direct_contexts::make_metal(&native, None)
            .ok_or_else(|| RenderError::backend("Skia Metal context creation failed"))?;
        // SAFETY: the window keeps this AppKit NSView alive; all layer access is on the main thread.
        let layer = unsafe { raw_window_metal::Layer::from_ns_view(view.ns_view) };
        let owns_layer = !layer.pre_existing();
        // SAFETY: into_raw transfers one retained CAMetalLayer reference.
        let layer = unsafe { Retained::<CAMetalLayer>::from_raw(layer.into_raw().as_ptr().cast()) }
            .ok_or_else(|| RenderError::backend("could not retain Metal layer"))?;
        layer.setDevice(Some(&device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        layer.setFramebufferOnly(false);
        layer.setPresentsWithTransaction(false);
        Ok(MetalPresenter {
            renderer: SkiaRenderer::new(limits),
            context,
            queue,
            layer,
            owns_layer,
            _window: window,
        })
    }
}

impl Drop for MetalPresenter {
    fn drop(&mut self) {
        if self.owns_layer {
            self.layer.removeFromSuperlayer();
        }
    }
}

impl Presenter for MetalPresenter {
    fn present(
        &mut self,
        scene: &Scene,
        frame: Frame,
        damage: &zui_render::renderer::FrameDamage,
    ) -> Result<Presentation, RenderError> {
        if !matches!(damage, zui_render::renderer::FrameDamage::Full) {
            return Err(RenderError::InvalidTarget);
        }
        let size = self.renderer.dimensions(&mut self.context, scene, frame)?;
        autoreleasepool(|_| {
            let pixels = CGSize::new(f64::from(size.0), f64::from(size.1));
            if self.layer.drawableSize() != pixels {
                self.layer.setDrawableSize(pixels);
            }
            let Some(drawable) = self.layer.nextDrawable() else {
                return Ok(Presentation::Retry);
            };
            let texture = drawable.texture();
            if (texture.width(), texture.height()) != (size.0 as usize, size.1 as usize) {
                return Ok(Presentation::Retry);
            }
            // SAFETY: the drawable owns this Metal texture through submission.
            let info = unsafe { mtl::TextureInfo::new(Retained::as_ptr(&texture) as mtl::Handle) };
            let target = gpu::backend_render_targets::make_mtl(size, &info);
            self.renderer.submit(
                &mut self.context,
                &target,
                SurfaceOrigin::TopLeft,
                ColorType::BGRA8888,
                scene,
                frame,
            )?;
            // Present on the same queue, after Skia's drawing commands.
            let buffer = self
                .queue
                .commandBuffer()
                .ok_or_else(|| RenderError::backend("could not allocate Metal command buffer"))?;
            let drawable: Retained<ProtocolObject<dyn MTLDrawable>> = (&drawable).into();
            buffer.presentDrawable(&drawable);
            buffer.commit();
            Ok(Presentation::Presented)
        })
    }
}

impl OffscreenRenderer for MetalPresenter {
    fn render(&mut self, scene: &Scene, frame: Frame) -> Result<PixelBuffer, RenderError> {
        self.renderer.readback(&mut self.context, scene, frame)
    }
}
