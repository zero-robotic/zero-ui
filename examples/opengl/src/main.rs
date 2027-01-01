mod triangle;
use std::{cell::RefCell, error::Error, rc::Rc, time::Duration};
use zui::api::{
    layout::{Dimension, Edges},
    view::View,
};
use zui::app::{Application, ViewAction};
use zui::platform::{WindowAction, WindowConfig, WindowEvent, WindowMetrics};
use zui::render::Renderer;
use zui::theme::Theme;
use zui::types::{Color, Extent, Size};
use zui::widgets::{Container, column, row};
use zui::{desktop::MessageApplication, ui::Ui};
use zui_opengl::OpenGlView;

struct Demo {
    gl: OpenGlView,
    smoke: Option<Duration>,
    deadline: Option<Duration>,
    error: Rc<RefCell<Option<String>>>,
}
#[derive(Clone, Copy)]
enum Message {
    Running(bool),
    Redraw,
}
impl Demo {
    fn view(&self, ui: &Ui<'_, Message>) -> View {
        let running = self.gl.frame_interval.is_some();
        column([
            ui.heading("OpenGL · 原生着色器绘制"),
            ui.text("点击画面或按左右方向键旋转；可暂停连续刷新后按需重绘。"),
            Container::new(View::new(self.gl.clone()).keyed("opengl").styled(
                zui::api::layout::LayoutStyle {
                    width: Dimension::Percent(1.0),
                    height: Dimension::Length(300.0),
                    ..Default::default()
                },
            ))
            .border(ui.theme().color(zui::theme::ColorRole::Border))
            .radius(8)
            .style(|s| s.padding = Edges::all(6.0))
            .build(),
            row([
                ui.button(
                    if running { "暂停" } else { "继续" },
                    Message::Running(!running),
                ),
                ui.button("重绘", Message::Redraw),
            ])
            .gap_xy(8.0, 0.0)
            .build(),
        ])
        .width(Dimension::Percent(1.0))
        .padding(16.0)
        .gap_xy(0.0, 12.0)
        .build()
    }
    fn message(&mut self, message: Message) {
        if let Message::Running(running) = message {
            self.gl.frame_interval = running.then_some(Duration::from_millis(16));
        }
        self.gl.request_redraw();
    }
    fn update(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> ViewAction {
        if let Some(error) = self.error.borrow().as_ref() {
            eprintln!("OpenGL failed: {error}");
            return ViewAction::exit();
        }
        match event {
            WindowEvent::Resumed => {
                self.gl.scale_factor = metrics.scale;
                self.deadline = self.smoke.map(|d| elapsed + d);
                ViewAction {
                    window: WindowAction {
                        redraw: true,
                        wake_at: self.deadline,
                        ..Default::default()
                    },
                    rebuild: true,
                }
            }
            WindowEvent::ScaleChanged | WindowEvent::Resized => {
                self.gl.scale_factor = metrics.scale;
                ViewAction::rebuild()
            }
            WindowEvent::Wake if self.deadline.is_some_and(|d| elapsed >= d) => ViewAction::exit(),
            WindowEvent::CloseRequested => ViewAction::exit(),
            _ => ViewAction::default(),
        }
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let renderer = Renderer::from_args(&mut args)?;
    let mut smoke = None;
    let mut snapshot = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke-ms" => {
                smoke = Some(Duration::from_millis(
                    args.next().ok_or("missing duration")?.parse()?,
                ))
            }
            "--snapshot" => snapshot = Some(args.next().ok_or("missing image path")?),
            _ => return Err(format!("unknown option: {arg}").into()),
        }
    }
    let mut desktop = zui::desktop::Desktop::default();
    let families = desktop.resolve_families(&[])?;
    let error = Rc::new(RefCell::new(None));
    let capture = error.clone();
    let mut gl = OpenGlView::new(Size::new(640.0, 300.0), triangle::Triangle::default)
        .on_error(move |e| *capture.borrow_mut() = Some(e.to_string()));
    gl.frame_interval = Some(Duration::from_millis(16));
    gl.scale_factor = if snapshot.is_some() { 2.0 } else { 1.0 };
    let model = Demo {
        gl,
        smoke,
        deadline: None,
        error: error.clone(),
    };
    let app = MessageApplication::new(
        model,
        Theme::desktop_dark(),
        families,
        Demo::message,
        Demo::view,
    )
    .on_window_event(Demo::update)
    .background_color(Color::rgb(16, 21, 28));
    let mut host = desktop.host(app)?;
    if let Some(path) = snapshot {
        use zui::render::OffscreenRenderer;
        let metrics = WindowMetrics {
            extent: Extent::new(1440, 960),
            scale: 2.0,
            occluded: false,
        };
        let mut scene = zui::paint::Scene::new();
        host.draw(&mut scene, metrics, Duration::ZERO)
            .map_err(|e| e.to_string())?;
        if let Some(e) = error.borrow().as_ref() {
            return Err(e.clone().into());
        }
        let pixels = zui_render_vello::CpuRenderer::default().render(
            &scene,
            zui::render::Frame {
                extent: metrics.extent,
                scale: metrics.scale,
                background: host.background(),
            },
        )?;
        let mut encoder = png::Encoder::new(std::fs::File::create(path)?, 1440, 960);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(pixels.pixels())?;
    } else {
        let report = zui::app::run(
            WindowConfig {
                title: "ZUI · OpenGL".into(),
                size: Size::new(720.0, 480.0),
                ..Default::default()
            },
            &renderer,
            host,
        )?;
        println!("events={}, redraws={}", report.events, report.redraws);
        if report.redraws == 0 {
            return Err("window never drew".into());
        }
    }
    if let Some(e) = error.borrow().as_ref() {
        return Err(e.clone().into());
    }
    Ok(())
}
