//! Small interactive example using ordinary state and typed messages.
use std::error::Error;
use zui::render::Renderer;
use zui::{prelude::*, ui::Ui, widgets::column};

fn update(count: &mut u64, value: u64) {
    *count = value;
}

fn view(count: &u64, ui: &Ui<'_, u64>) -> View {
    let count = ui.field(*count, std::convert::identity);
    column([
        ui.heading(format!("点击次数：{}", count.value())),
        count.button("加一", |n| n.saturating_add(1)),
    ])
    .padding(24.0)
    .gap(16.0)
    .build()
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let renderer = Renderer::from_args(&mut args)?;
    if let Some(arg) = args.next() {
        return Err(format!("unexpected argument: {arg}").into());
    }
    Desktop::application(0)
        .title("ZUI · 最小计数器")
        .size(360.0, 180.0)
        .renderer(renderer)
        .update(update)
        .view(view)
        .run()
}

#[cfg(test)]
mod tests;
