//! cargo run -p zui --example pages
use zui::ui::LayoutExt;
use zui::{
    app::{reactive::Region, state::Property},
    desktop::Desktop,
    navigation::{PageCache, PageUi, Route, Router},
    render::Renderer,
    widgets::NumericRange,
};

struct Audio {
    enabled: Property<bool>,
    volume: Property<f64>,
}

#[derive(Clone)]
enum Screen {
    Home,
    EditVolume(f64),
    Sound,
}

impl Route for Screen {
    type State = Audio;
    type Output = f64;

    fn cache(&self) -> PageCache {
        match self {
            Self::Home => PageCache::Dispose,
            Self::EditVolume(_) | Self::Sound => PageCache::KeepAlive,
        }
    }

    fn build(&self, ui: &mut PageUi<'_, Self>) -> Region {
        let audio = ui.shared();
        let enabled = &audio.enabled;
        match self {
            Self::Home => ui
                .column([
                    ui.heading("声音设置"),
                    ui.display(&audio.volume, |v| format!("已保存音量 {v:.0}%")),
                    ui.checkbox("启用声音").bind(enabled).build(),
                    ui.button("编辑音量")
                        .on_click(|nav| {
                            let current = nav.state().volume.get();
                            nav.open(Self::EditVolume(current), |audio, result| {
                                if let Some(value) = result {
                                    audio.volume.set(value).unwrap();
                                }
                            });
                        })
                        .build(),
                ])
                .gap(12.),
            Self::EditVolume(initial) => {
                let draft = ui.state(*initial);
                let controls = ui.enabled_by(enabled);
                let range = NumericRange::new(0., 100., 1.).unwrap();
                let slider = controls.slider(range).bind(&draft);
                let reset = controls.button("还原");
                ui.connect(reset.clicked(), slider.set_to(*initial));
                ui.column([
                    ui.heading("编辑音量"),
                    slider.build(),
                    controls.number_input(range).bind(&draft).build(),
                    ui.row([reset.build(), ui.link("声音开关", Self::Sound)])
                        .gap(12.),
                    ui.button("保存")
                        .on_click(move |nav| nav.finish(draft.get()))
                        .build(),
                    ui.button("取消").on_click(Router::back).build(),
                ])
                .gap(12.)
            }
            Self::Sound => ui
                .column([
                    ui.heading("开关直接同步，音量草稿保留"),
                    ui.switch().bind(enabled).build(),
                    ui.button("返回编辑").on_click(Router::back).build(),
                ])
                .gap(12.),
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let renderer = Renderer::from_args(&mut std::env::args().skip(1).peekable())?;
    Desktop::pages(Screen::Home, |scope| Audio {
        enabled: scope.property(true),
        volume: scope.property(50.),
    })
    .title("ZUI · 页面联动")
    .size(400., 360.)
    .renderer(renderer)
    .run()
}
