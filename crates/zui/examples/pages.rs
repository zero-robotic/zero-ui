//! cargo run -p zui --example pages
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
        let audio = ui.state();
        match self {
            Self::Home => ui.column(
                [
                    ui.heading("声音设置"),
                    ui.display(&audio.volume, |v| format!("已保存音量 {v:.0}%")),
                    ui.checkbox("启用声音", &audio.enabled),
                    ui.button("编辑音量", |nav| {
                        let current = nav.state().volume.get();
                        nav.open(Self::EditVolume(current), |audio, result| {
                            if let Some(value) = result {
                                audio.volume.set(value).unwrap();
                            }
                        });
                    }),
                ],
                12.,
            ),
            Self::EditVolume(initial) => {
                let draft = ui.property(*initial);
                let range = NumericRange::new(0., 100., 1.).unwrap();
                let editors = ui.enabled_by(&audio.enabled);
                ui.column(
                    [
                        ui.heading("编辑音量"),
                        editors.slider(&draft, range),
                        editors.number_input(&draft, range),
                        ui.link("声音开关", Self::Sound),
                        ui.button("保存", move |nav| nav.finish(draft.get())),
                        ui.button("取消", Router::back),
                    ],
                    12.,
                )
            }
            Self::Sound => ui.column(
                [
                    ui.heading("开关直接同步，音量草稿保留"),
                    ui.switch(&audio.enabled),
                    ui.button("返回编辑", Router::back),
                ],
                12.,
            ),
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
