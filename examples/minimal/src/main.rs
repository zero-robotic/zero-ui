//! Small interactive example using ordinary state and typed messages.
use std::error::Error;
use zui::{prelude::*, ui::Ui, widgets::column};

#[derive(Clone, Copy)]
enum Message {
    Increment,
}

fn update(count: &mut u64, _: Message) {
    *count = count.saturating_add(1);
}

fn view(count: &u64, ui: &Ui<'_, Message>) -> View {
    column([
        ui.heading(format!("点击次数：{count}")),
        ui.button("加一", Message::Increment),
    ])
    .padding(24.0)
    .gap(16.0)
    .build()
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let backend = Backend::from_args(&mut args)?;
    if let Some(arg) = args.next() {
        return Err(format!("unknown argument: {arg}; expected optional cpu or gpu").into());
    }
    Desktop::application(0)
        .title("ZUI · 最小计数器")
        .size(360.0, 180.0)
        .backend(backend)
        .update(update)
        .view(view)
        .run()
}

#[cfg(test)]
mod tests;
