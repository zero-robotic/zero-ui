mod support;
use support::{Model, events, percentile};

use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use zui_desktop::app::{Application, WidgetHost};
use zui_render::paint::Scene;
use zui_render::platform::WindowMetrics;
use zui_render::renderer::Frame;
use zui_render::types::{Color, Extent};
use zui_render_vello::DamageConfig;
use zui_render_vello::GpuRenderer;

fn main() {
    let arguments: Vec<_> = std::env::args().collect();
    let mode = arguments.get(1).map(String::as_str).unwrap_or("retained");
    assert!(matches!(mode, "full" | "retained"));
    let samples: usize = arguments
        .get(2)
        .map(|value| value.parse().unwrap())
        .unwrap_or(120);
    let scale: f64 = arguments
        .get(3)
        .map(|value| value.parse().unwrap())
        .unwrap_or(1.0);
    assert!(samples > 0 && scale > 0.0);
    println!(
        "mode,scenario,scale,samples,gpu_p50_us,gpu_p95_us,frame_p50_us,frame_p95_us,submit_p50_us,submit_p95_us,last_rasterized_pixels"
    );
    for kind in [
        "local_text",
        "local_text_scoped",
        "color",
        "popup",
        "burst32",
        "pointer32",
        "virtual_idle",
        "full_damage",
    ] {
        let mut gpu_times = Vec::new();
        let mut frame_times = Vec::new();
        let mut submit_times = Vec::new();
        let mut rasterized = 0;
        for timestamps in [false, true] {
            let mut text = zui_desktop::text::ParleyText::default();
            let families = text
                .register_font(Arc::from(
                    include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
                ))
                .unwrap();
            let mut host = WidgetHost::new(
                Model {
                    kind,
                    value: 0,
                    families,
                },
                zui_desktop::layout::TaffyLayout::default(),
                text,
                Default::default(),
            )
            .unwrap();
            let metrics = WindowMetrics {
                extent: Extent::new((800.0 * scale) as u32, (480.0 * scale) as u32),
                scale,
                occluded: false,
            };
            let frame = Frame {
                extent: metrics.extent,
                scale,
                background: Color::BLACK,
            };
            let mut renderer = pollster::block_on(GpuRenderer::new(Default::default())).unwrap();
            if kind == "local_text" && !timestamps {
                eprintln!(
                    "adapter={}, mode={mode}, scale={scale}",
                    renderer.adapter_name()
                );
            }
            if mode == "full" {
                renderer.set_damage_config(DamageConfig {
                    max_pixel_bytes: 0,
                    ..Default::default()
                });
            }
            renderer.set_gpu_timing_enabled(timestamps).unwrap();
            let target = renderer.device().create_texture(&wgpu::TextureDescriptor {
                label: Some("GPU benchmark presentation target"),
                size: wgpu::Extent3d {
                    width: frame.extent.width,
                    height: frame.extent.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: renderer.target_format(),
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = target.create_view(&Default::default());
            let mut scene = Scene::new();
            host.draw_frame(&mut scene, metrics, Duration::ZERO, None)
                .unwrap();
            for iteration in 0..samples + 30 {
                let elapsed = Duration::from_millis(iteration as u64 * 16);
                let events = events(kind);
                let begin = Instant::now();
                host.update_batch(events, metrics, elapsed).unwrap();
                let previous =
                    (iteration > 0 && renderer.supports_updates(frame.extent)).then_some(frame);
                let (_, damage) = host
                    .draw_frame(&mut scene, metrics, elapsed, previous)
                    .unwrap();
                renderer
                    .render_to_view(&scene, frame, &view, &damage)
                    .unwrap();
                let submitted = Instant::now();
                renderer
                    .device()
                    .poll(wgpu::PollType::wait_indefinitely())
                    .unwrap();
                let complete = Instant::now();
                let gpu_time = if timestamps {
                    renderer.take_gpu_time().unwrap()
                } else {
                    Duration::ZERO
                };
                if iteration >= 30 {
                    if timestamps {
                        gpu_times.push(gpu_time.as_secs_f64() * 1e6);
                    } else {
                        frame_times.push((complete - begin).as_secs_f64() * 1e6);
                        submit_times.push((submitted - begin).as_secs_f64() * 1e6);
                    }
                }
            }
            rasterized = if mode == "full" {
                u64::from(frame.extent.width) * u64::from(frame.extent.height)
            } else {
                renderer.damage_stats().rasterized_pixels
            };
        }
        println!(
            "{mode},{kind},{scale},{samples},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{rasterized}",
            percentile(&mut gpu_times, 0.5),
            percentile(&mut gpu_times, 0.95),
            percentile(&mut frame_times, 0.5),
            percentile(&mut frame_times, 0.95),
            percentile(&mut submit_times, 0.5),
            percentile(&mut submit_times, 0.95)
        );
    }
}
