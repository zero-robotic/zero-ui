//! A counter with one local property and two controls.
use std::error::Error;
use zui::{
    app::{reactive::Region, state::Property},
    desktop::{Desktop, Panel},
    render::Renderer,
    ui::{LayoutExt, ReactiveUi},
};

fn counter(ui: &ReactiveUi<'_, Panel>, count: Property<u64>) -> Region {
    let label = ui.display(&count, |n| format!("点击次数：{n}"));
    let increment = ui.button("加一").on_click(move |_| {
        count.set(count.get().saturating_add(1)).unwrap();
    });
    ui.column([label, increment.build()]).padding(24.).gap(16.)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let renderer = Renderer::from_args(&mut args)?;
    if let Some(arg) = args.next() {
        return Err(format!("unexpected argument: {arg}").into());
    }
    Desktop::reactive(|ui| counter(ui, ui.state(0)))
        .title("ZUI · 最小计数器")
        .size(360.0, 180.0)
        .renderer(renderer)
        .run()
}

#[cfg(test)]
mod tests;
