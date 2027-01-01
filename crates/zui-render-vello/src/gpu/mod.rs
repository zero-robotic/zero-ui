//! Vello GPU adapter for ZUI's portable drawing protocol.
mod images;
mod readback;
mod retained;
mod surface;
#[cfg(feature = "profiling")]
mod timing;

pub use surface::GpuSurface;

use crate::common::{
    Canvas,
    kurbo::{Affine, BezPath, Stroke},
    peniko::Color,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use zui_render::paint::Scene;
use zui_render::renderer::{Frame, OffscreenRenderer, PixelBuffer, RenderError, RenderLimits};

/// Owns a GPU device for offscreen work. A separate surface integration can use
/// `render_to_view` without a CPU readback on each frame.
pub struct GpuRenderer {
    #[cfg(feature = "profiling")]
    timing: Option<timing::GpuTiming>,
    retained: Option<retained::Retention>,
    damage_config: crate::DamageConfig,
    lost: Arc<AtomicBool>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: vello_gpu::Renderer,
    resources: vello_gpu::Resources,
    fonts: crate::common::FontCache,
    preparer: crate::common::ScenePreparer,
    images: images::Images,
    scene: vello_gpu::Scene,
    limits: RenderLimits,
    adapter_name: String,
    target_format: wgpu::TextureFormat,
    depth: Option<(u16, u16, wgpu::TextureView)>,
}

impl GpuRenderer {
    pub fn set_glyph_error_policy(&mut self, policy: crate::GlyphErrorPolicy) {
        self.preparer.set_glyph_error_policy(policy);
        self.invalidate_retained();
    }
    pub fn glyph_preparation_stats(&self) -> &crate::GlyphPreparationStats {
        self.preparer.stats()
    }

    pub async fn new(limits: RenderLimits) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .map_err(RenderError::backend)?;
        Self::from_adapter(&adapter, wgpu::TextureFormat::Rgba8Unorm, limits).await
    }

    async fn from_adapter(
        adapter: &wgpu::Adapter,
        target_format: wgpu::TextureFormat,
        limits: RenderLimits,
    ) -> Result<Self, RenderError> {
        let adapter_name = adapter.get_info().name;
        let descriptor = wgpu::DeviceDescriptor::default();
        #[cfg(feature = "profiling")]
        let descriptor = {
            let mut descriptor = descriptor;
            let features = wgpu::Features::TIMESTAMP_QUERY;
            if adapter.features().contains(features) {
                descriptor.required_features = features;
            }
            descriptor
        };
        let (device, queue) = adapter
            .request_device(&descriptor)
            .await
            .map_err(RenderError::backend)?;
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Relaxed));
        let (renderer, resources) = vello_gpu::Renderer::new(
            &device,
            &vello_gpu::RenderTargetConfig {
                format: target_format,
                width: 1,
                height: 1,
            },
        );
        let maximum = device.limits().max_texture_dimension_2d;
        Ok(Self {
            #[cfg(feature = "profiling")]
            timing: None,
            retained: None,
            damage_config: Default::default(),
            lost,
            device,
            queue,
            renderer,
            resources,
            fonts: crate::common::FontCache::default(),
            preparer: crate::common::ScenePreparer::with_max_bitmap_dimension(maximum),
            images: images::Images::default(),
            scene: vello_gpu::Scene::new(1, 1),
            limits,
            adapter_name,
            target_format,
            depth: None,
        })
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// Adapter-level interop only. Framework paint contracts never expose wgpu.
    /// The view must use this device, the renderer's target format, matching extent, one sample,
    /// and RENDER_ATTACHMENT usage. Callers retain surface ownership.
    pub fn render_to_view(
        &mut self,
        scene: &Scene,
        frame: Frame,
        view: &wgpu::TextureView,
        damage: &zui_render::renderer::FrameDamage,
    ) -> Result<(), RenderError> {
        if !matches!(damage, zui_render::renderer::FrameDamage::Full)
            && !self.supports_updates(frame.extent)
        {
            return Err(RenderError::InvalidTarget);
        }
        let prepared = self.prepare_scene(scene, frame)?;
        self.render_prepared_to_view(&prepared, frame, view, damage)
    }

    fn render_prepared_to_view(
        &mut self,
        prepared: &crate::common::PreparedScene,
        frame: Frame,
        view: &wgpu::TextureView,
        damage: &zui_render::renderer::FrameDamage,
    ) -> Result<(), RenderError> {
        if frame.extent.rgba_len().unwrap().saturating_mul(2) <= self.damage_config.max_pixel_bytes
        {
            return self.with_retained(prepared, frame, damage, |renderer, retained| {
                retained.present(renderer, view)
            });
        }
        self.retained = None;
        let (width, height) = self.prepare_full(prepared, frame)?;
        let mut encoder = self.begin_submission(Some(view));
        self.encode(&mut encoder, view, width, height)?;
        self.end_submission(encoder, Some(view));
        Ok(())
    }

    fn begin_submission(&self, _view: Option<&wgpu::TextureView>) -> wgpu::CommandEncoder {
        let encoder = self.device.create_command_encoder(&Default::default());
        #[cfg(feature = "profiling")]
        let encoder = {
            let mut encoder = encoder;
            if let Some(timing) = &self.timing {
                timing.begin(&mut encoder, _view.unwrap());
            }
            encoder
        };
        encoder
    }

    fn end_submission(&self, encoder: wgpu::CommandEncoder, _view: Option<&wgpu::TextureView>) {
        #[cfg(feature = "profiling")]
        let encoder = {
            let mut encoder = encoder;
            if let Some(timing) = &self.timing {
                timing.end(&mut encoder, _view.unwrap());
            }
            encoder
        };
        self.queue.submit([encoder.finish()]);
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    fn prepare_full(
        &mut self,
        prepared: &crate::common::PreparedScene,
        frame: Frame,
    ) -> Result<(u16, u16), RenderError> {
        self.prepare_resources(prepared.scene(), false)?;
        self.prepare_region(
            prepared,
            frame,
            crate::common::damage::DamageRect::full(frame),
            None,
        )
    }

    fn prepare_scene(
        &mut self,
        scene: &Scene,
        frame: Frame,
    ) -> Result<crate::common::PreparedScene, RenderError> {
        if self.lost.load(Ordering::Relaxed) {
            return Err(RenderError::DeviceLost);
        }
        let result = crate::common::dimensions(frame, self.limits).and_then(|_| {
            let maximum = self.device.limits().max_texture_dimension_2d;
            if frame.extent.width > maximum || frame.extent.height > maximum {
                return Err(RenderError::TargetTooLarge);
            }
            self.preparer.prepare(scene, frame.scale, self.limits)
        });
        if result.is_err() {
            self.invalidate_retained();
        }
        result
    }

    fn prepare_resources(&mut self, scene: &Scene, regional: bool) -> Result<(), RenderError> {
        self.fonts.prepare(scene, regional);
        self.images
            .prepare(scene, regional, &self.device, &self.queue)
    }

    fn prepare_region(
        &mut self,
        prepared: &crate::common::PreparedScene,
        frame: Frame,
        region: crate::common::damage::DamageRect,
        plan: Option<&crate::common::damage::DamagePlan>,
    ) -> Result<(u16, u16), RenderError> {
        let (width, height) = (region.width as u16, region.height as u16);
        let scene = prepared.scene();
        self.scene.reset_and_resize(width, height);
        crate::common::replay_filtered(
            scene,
            frame,
            region,
            &mut self.fonts,
            &mut GpuCanvas(&mut self.scene, &mut self.resources, &self.images),
            plan,
        )?;
        Ok((width, height))
    }

    fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        width: u16,
        height: u16,
    ) -> Result<(), RenderError> {
        let size = vello_gpu::RenderSize { width, height };
        if !self
            .depth
            .as_ref()
            .is_some_and(|(w, h, _)| *w == width && *h == height)
        {
            self.depth = Some((
                width,
                height,
                vello_gpu::Renderer::create_depth_texture_view(&self.device, &size),
            ));
        }
        self.renderer
            .render(
                &self.scene,
                &mut self.resources,
                &self.device,
                &self.queue,
                encoder,
                &size,
                view,
                self.depth.as_ref().map(|(_, _, view)| view),
                &self.images.bindings,
                vello_gpu::TargetInit::Clear(vello_gpu::ClearSettings::default()),
            )
            .map_err(RenderError::backend)
    }
}

impl OffscreenRenderer for GpuRenderer {
    fn render(&mut self, scene: &Scene, frame: Frame) -> Result<PixelBuffer, RenderError> {
        let prepared = self.prepare_scene(scene, frame)?;
        self.render_prepared(&prepared, frame)
    }
}

impl GpuRenderer {
    fn render_prepared(
        &mut self,
        prepared: &crate::common::PreparedScene,
        frame: Frame,
    ) -> Result<PixelBuffer, RenderError> {
        let (width, height) = self.prepare_full(prepared, frame)?;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ZUI offscreen target"),
            size: wgpu::Extent3d {
                width: frame.extent.width,
                height: frame.extent.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.encode(&mut encoder, &view, width, height)?;
        let mut pixels = readback::copy(
            &self.device,
            &self.queue,
            encoder,
            &texture,
            frame.extent,
            self.limits,
        )?;
        if self.target_format == wgpu::TextureFormat::Bgra8Unorm {
            for pixel in pixels.pixels_mut().as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        Ok(pixels)
    }
}

struct GpuCanvas<'a>(
    &'a mut vello_gpu::Scene,
    &'a mut vello_gpu::Resources,
    &'a images::Images,
);
impl Canvas for GpuCanvas<'_> {
    fn image(
        &mut self,
        image: &zui_render::paint::ImageResource,
        sampling: zui_render::paint::ImageSampling,
    ) -> Result<(), RenderError> {
        use crate::common::kurbo::Shape;
        let mut sampler = crate::common::image_sampler(sampling);
        // Vello GPU 0.3 Pad clamps to size - 1 before subtracting the
        // half-texel offset. Reflect preserves the last texel center inside
        // our image rectangle. The bilinear taps themselves are clamped.
        if sampling == zui_render::paint::ImageSampling::Bilinear {
            sampler.x_extend = crate::common::peniko::Extend::Reflect;
            sampler.y_extend = crate::common::peniko::Extend::Reflect;
        }
        self.0.set_paint(crate::common::paint::Image {
            image: self.2.source(image)?,
            sampler,
        });
        let e = image.extent();
        self.0.fill_path(
            &crate::common::kurbo::Rect::new(0.0, 0.0, e.width as f64, e.height as f64)
                .to_path(0.1),
        );
        Ok(())
    }
    fn glyphs(
        &mut self,
        run: &zui_render::paint::GlyphRun,
        font: &crate::common::peniko::FontData,
        color: Color,
    ) -> Result<(), RenderError> {
        self.0.set_paint(color);
        self.0
            .glyph_run(self.1, font)
            .font_size(run.font_size)
            .glyph_transform(crate::common::glyph_transform(run))
            .font_embolden(crate::common::font_embolden(run))
            // Grid-fit small text at the renderer’s device scale.
            .hint(true)
            .normalized_coords(crate::common::coords(run))
            .fill_glyphs(crate::common::glyphs(run))
            .map_err(RenderError::backend)
    }
    fn transform(&mut self, transform: Affine) {
        self.0.set_transform(transform);
    }
    fn push_layer(
        &mut self,
        blend: vello_common::peniko::BlendMode,
        opacity: f32,
        filter: Option<vello_common::filter_effects::Filter>,
    ) {
        self.0
            .push_layer(None, Some(blend), Some(opacity), None, filter);
    }
    fn pop_layer(&mut self) {
        self.0.pop_layer();
    }
    fn fill(
        &mut self,
        path: &BezPath,
        paint: vello_common::paint::PaintType,
        rule: vello_common::peniko::Fill,
    ) {
        self.0.set_fill_rule(rule);
        self.0.set_paint(paint);
        self.0.fill_path(path);
        self.0.set_fill_rule(vello_common::peniko::Fill::NonZero);
    }
    fn stroke(&mut self, path: &BezPath, color: vello_common::paint::PaintType, stroke: Stroke) {
        self.0.set_stroke(stroke);
        self.0.set_paint(color);
        self.0.stroke_path(path);
    }
    fn push_clip(&mut self, path: &BezPath) {
        self.0.push_clip_path(path);
    }
    fn pop_clip(&mut self) {
        self.0.pop_clip();
    }
}
