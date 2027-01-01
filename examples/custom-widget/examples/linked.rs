//! A slider and a read-only custom meter share one normalized value.
use custom_widget::MeterView;
use zui::render::Renderer;
use zui::{
    prelude::*,
    ui::Ui,
    widgets::{NumericRange, SliderView, column},
};

fn view(value: &f64, ui: &Ui<'_, f64>) -> View {
    let level = ui.field(*value, std::convert::identity);
    let range = NumericRange::new(0.0, 1.0, 0.05).expect("valid meter range");
    column([
        level.editor(|v, id| SliderView::themed(ui.theme(), range, v, id)),
        View::new(
            MeterView::new(level.value(), Color::WHITE, Color::BLACK)
                .expect("slider produces normalized values"),
        ),
    ])
    .padding(16.0)
    .gap(12.0)
    .build()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    Desktop::application(0.5)
        .renderer(Renderer::VelloCpu)
        .title("ZUI · Meter")
        .size(320.0, 160.0)
        .update(|level, value| *level = value)
        .view(view)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use zui::{
        app::Application,
        desktop::DesktopHost,
        platform::{InputEvent, Key, KeyInput, WindowEvent, WindowMetrics},
        types::Extent,
    };
    use zui_render::paint::{Command, Path, Scene};

    #[test]
    fn moving_slider_updates_the_painted_meter() {
        let mut host = Desktop::application(0.5)
            .update(|level, value| *level = value)
            .view(view)
            .host()
            .unwrap();
        let metrics = WindowMetrics {
            extent: Extent::new(320, 160),
            scale: 1.0,
            occluded: false,
        };
        for (key, expected) in [(Key::Tab, 0.5), (Key::End, 1.0), (Key::ArrowLeft, 0.95)] {
            let event = WindowEvent::Input(InputEvent::Key(KeyInput {
                key,
                pressed: true,
                repeat: false,
                text: None,
                modifiers: Default::default(),
            }));
            host.update(event, metrics, Duration::ZERO).unwrap();
            assert!((*host.model().state() - expected).abs() < 1e-9);
            let mut scene = Scene::new();
            host.draw(&mut scene, metrics, Duration::ZERO).unwrap();
            let tree = host.view_context();
            let meter = tree.children(tree.root()).unwrap()[1];
            let size = tree.presented_bounds(meter).unwrap().size;
            let fill = Path::rectangle(Rect::new(
                0.0,
                0.0,
                size.width * *host.model().state(),
                size.height,
            ));
            assert!(scene.commands().iter().any(|cmd| matches!(cmd, Command::Fill { path, brush:zui_render::paint::Brush::Solid(color), .. } if *color == Color::WHITE && *path == fill)));
        }
    }
}
