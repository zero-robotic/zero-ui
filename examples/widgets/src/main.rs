use std::{error::Error, time::Duration};
use zui::platform::WindowConfig;
use zui::render::Renderer;
use zui::types::Size;
mod app;
mod pages;
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1).peekable();
    let renderer = Renderer::from_args(&mut args)?;
    let mut smoke = None;
    let mut page = pages::Page::Basic;
    let mut config = WindowConfig {
        title: "ZUI · 控件展厅".into(),
        size: Size::new(1100.0, 800.0),
        ..Default::default()
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--no-titlebar" => config.decorations = false,
            "--no-minimize" => config.minimize_button = false,
            "--no-maximize" => config.maximize_button = false,
            "--no-close" => config.close_button = false,
            "--page" => {
                page = pages::Page::from_key(&args.next().ok_or("missing page")?)
                    .ok_or("unknown page")?
            }
            "--smoke-ms" => {
                smoke = Some(Duration::from_millis(
                    args.next().ok_or("missing duration")?.parse()?,
                ))
            }
            _ => return Err(format!("unknown option: {arg}").into()),
        }
    }
    let report = app::run(config, &renderer, smoke, page)?;
    println!("events={}, redraws={}", report.events, report.redraws);
    if report.redraws == 0 {
        return Err("window never drew".into());
    }
    Ok(())
}
