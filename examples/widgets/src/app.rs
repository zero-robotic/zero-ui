mod views;
use crate::pages::{
    Page, basic, bindings, composition, dashboard, data, forms, interactions, overlays,
};
use composition::Extras;
use std::{error::Error, time::Duration};
use zui::api::{
    action::{ActionEvent, ActionId},
    layout::{Dimension, Edges},
    view::View,
};
use zui::app::{Backend, ViewAction, ViewApplication, ViewUpdate};
use zui::platform::{
    InputEvent, Key, RunReport, WindowAction, WindowConfig, WindowEvent, WindowMetrics,
};
use zui::theme::{ColorRole, Theme, TypeRole};
use zui::types::{Color, Size};
use zui::widgets::{
    ButtonActivated, ButtonView, CheckChanged, CheckState, RadioChanged, RadioOptionId,
    SliderChanged, StepperChanged, TextInputEvent, TextView, column, row,
};

pub fn run(
    config: WindowConfig,
    backend: Backend,
    smoke: Option<Duration>,
    page: Page,
) -> Result<RunReport, Box<dyn Error>> {
    let mut desktop = zui::desktop::Desktop::default();
    let families = desktop.resolve_families(&[])?;
    let mut model = Demo::new(families.clone(), smoke);
    if page == Page::Bindings {
        model.bindings =
            zui::app::reactive::ReactiveApplication::with_tasks(|scope, events, tasks| {
                bindings::Settings::create(scope, events, tasks, families, smoke)
            });
    }
    model.message(Message::Navigate(page));
    desktop.run(config, backend, model)
}
struct Demo {
    bindings: zui::app::reactive::ReactiveApplication<bindings::Settings>,
    dashboard: dashboard::Demo,
    force_root: std::cell::Cell<bool>,
    elapsed: Duration,
    overlays: overlays::State,
    data: data::State,
    forms: forms::State,
    interactions: interactions::State,
    extras: Extras,
    families: Vec<String>,
    light: bool,
    basic: basic::State,
    page: Page,
    smoke: Option<Duration>,
    deadline: Option<Duration>,
    switch_at: Option<Duration>,
}
enum Message {
    OpenSelect(zui::types::Rect),
    OpenCombo(zui::types::Rect),
    OpenDate(bool, zui::types::Rect),
    Dashboard(dashboard::Message),
    ToggleTheme,
    Navigate(Page),
    SetDetails(CheckState),
    SetMode(RadioOptionId),
    SetLevel(f64),
    SetInput(String),
    Extra(composition::Message),
    Overlays(overlays::Message),
    DataViews(data::Message),
    Catalog(forms::Message),
    Advanced(interactions::Message),
}
impl Demo {
    fn new(families: Vec<String>, smoke: Option<Duration>) -> Self {
        Self {
            bindings: zui::app::reactive::ReactiveApplication::with_tasks(
                |scope, events, tasks| {
                    bindings::Settings::create(scope, events, tasks, families.clone(), None)
                },
            ),
            dashboard: dashboard::Demo::new(families.clone()).expect("valid chart capacity"),
            force_root: std::cell::Cell::new(true),
            elapsed: Duration::ZERO,
            extras: Extras::new(),
            overlays: overlays::State::default(),
            data: data::State::default(),
            forms: forms::State::default(),
            interactions: interactions::State::default(),
            families,
            light: false,
            basic: basic::State::default(),
            page: Page::Basic,
            smoke,
            deadline: None,
            switch_at: None,
        }
    }

    fn theme(&self) -> Theme {
        if self.light {
            Theme::desktop_light()
        } else {
            Theme::desktop_dark()
        }
    }
}
impl ViewApplication for Demo {
    type Message = Message;
    fn connected(&mut self, window: &dyn zui::platform::NativeWindow) {
        self.bindings.connected(window);
    }
    fn disconnected(&mut self) {
        self.bindings.disconnected();
    }
    fn view_is_dirty(&self) -> bool {
        self.page == Page::Bindings && self.bindings.view_is_dirty()
    }
    fn view_update(&self, tree: &zui::app::ViewContext<'_>) -> ViewUpdate {
        if self.page == Page::Bindings
            && !self.force_root.get()
            && let update @ ViewUpdate::Subtree { .. } = self.bindings.view_update(tree)
        {
            return update;
        }
        ViewUpdate::Root(self.view())
    }
    fn action(&mut self, event: &ActionEvent, tree: &zui::app::ViewContext<'_>) -> ViewAction {
        if self.page == Page::Bindings {
            let mut node = Some(event.source);
            while let Some(id) = node {
                if tree.key(id).ok().flatten() == Some(&zui::api::view::Key::from("page-bindings"))
                {
                    return self.bindings.action(event, tree);
                }
                node = tree.parent(id).ok().flatten();
            }
        }
        if let Some(message) = self.map_action_with_tree(event, tree) {
            self.message(message)
        } else {
            ViewAction::default()
        }
    }
    fn map_action(&self, event: &ActionEvent) -> Option<Message> {
        if let Some(page) = Page::from_action(event) {
            return Some(Message::Navigate(page));
        }
        if self.page == Page::Dashboard && (700..=702).contains(&event.action.id.0) {
            return self.dashboard.map_action(event).map(Message::Dashboard);
        }
        match event.action.id {
            ActionId(1) if event.action.payload::<ButtonActivated>().is_some() => {
                Some(Message::ToggleTheme)
            }
            ActionId(2) => event
                .action
                .payload::<CheckChanged>()
                .map(|change| Message::SetDetails(change.state)),
            ActionId(3) => event
                .action
                .payload::<RadioChanged>()
                .map(|change| Message::SetMode(change.selected)),
            ActionId(4) => event
                .action
                .payload::<SliderChanged>()
                .map(|change| Message::SetLevel(change.value)),
            ActionId(6) => event
                .action
                .payload::<StepperChanged>()
                .map(|change| Message::SetLevel(change.value)),
            ActionId(5) => match event.action.payload::<TextInputEvent>() {
                Some(TextInputEvent::Changed(text)) => Some(Message::SetInput(text.clone())),
                _ => None,
            },
            _ => self
                .overlays
                .map(event)
                .map(Message::Overlays)
                .or_else(|| self.data.map(event).map(Message::DataViews))
                .or_else(|| self.forms.map(event).map(Message::Catalog))
                .or_else(|| self.interactions.map(event).map(Message::Advanced))
                .or_else(|| self.extras.map_action(event).map(Message::Extra)),
        }
    }
    fn map_action_with_tree(
        &self,
        event: &ActionEvent,
        tree: &zui::app::ViewContext<'_>,
    ) -> Option<Message> {
        let select = event.action.id == ActionId(100)
            && event.action.payload::<zui::widgets::SelectEvent>()
                == Some(&zui::widgets::SelectEvent::Open);
        let combo = event.action.id == ActionId(400)
            && event.action.payload::<zui::widgets::ComboBoxEvent>()
                == Some(&zui::widgets::ComboBoxEvent::Open);
        let date = matches!(event.action.id, ActionId(302) | ActionId(303))
            && event.action.payload::<zui::widgets::DateEvent>()
                == Some(&zui::widgets::DateEvent::Open);
        if select || combo || date {
            let mut anchor = tree.presented_bounds(event.source).ok()?;
            let root = tree.presented_bounds(tree.root()).ok()?;
            anchor.origin.x -= root.origin.x;
            anchor.origin.y -= root.origin.y;
            return Some(if select {
                Message::OpenSelect(anchor)
            } else if date {
                Message::OpenDate(event.action.id == ActionId(302), anchor)
            } else {
                Message::OpenCombo(anchor)
            });
        }
        self.map_action(event)
    }
    fn message(&mut self, message: Message) -> ViewAction {
        self.force_root.set(true);
        match message {
            Message::Dashboard(message) => {
                let response = self.dashboard.message(message);
                return self.schedule(response);
            }
            Message::OpenSelect(anchor) => {
                self.overlays.select_anchor = Some(anchor);
                self.overlays.apply(
                    overlays::Message::Select(zui::widgets::SelectEvent::Open),
                    &mut self.light,
                );
            }
            Message::OpenCombo(anchor) => {
                self.interactions.anchor = Some(anchor);
                self.interactions.apply(interactions::Message::Combo(
                    zui::widgets::ComboBoxEvent::Open,
                ));
            }
            Message::OpenDate(start, anchor) => self.forms.open_date(start, anchor),
            Message::Navigate(page) => {
                self.overlays.close();
                self.interactions.close_anchored();
                self.forms.apply(forms::Message::CloseDate);
                self.page = page;
                self.dashboard
                    .set_active(page == Page::Dashboard, self.elapsed);
            }
            Message::ToggleTheme => {
                self.light = !self.light;
                self.bindings.component().light.set(self.light).unwrap();
                self.dashboard.light = self.light;
            }
            Message::SetDetails(state) => self.basic.details = state,
            Message::SetMode(mode) => self.basic.mode = mode,
            Message::SetLevel(level) => self.basic.level = level,
            Message::SetInput(text) => self.basic.input = text,
            Message::Catalog(message) => self.forms.apply(message),
            Message::Advanced(message) => self.interactions.apply(message),
            Message::DataViews(message) => self.data.apply(message),
            Message::Extra(message) => self.extras.message(message),
            Message::Overlays(message) => self.overlays.apply(message, &mut self.light),
        }
        self.bindings.component().light.set(self.light).unwrap();
        self.dashboard.light = self.light;
        println!(
            "control message: light={}, details={:?}, mode={:?}, level={}",
            self.light, self.basic.details, self.basic.mode, self.overlays.level
        );
        self.schedule(ViewAction::rebuild())
    }
    fn view(&self) -> View {
        self.force_root.set(false);
        self.gallery()
    }
    fn update(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> ViewAction {
        self.elapsed = elapsed;
        let binding_action = self.bindings.update(event.clone(), metrics, elapsed);
        let dashboard_action = self.dashboard.update(event.clone(), metrics, elapsed);
        let mut action = self.update_shell(event, metrics, elapsed);
        action.rebuild |= self.page == Page::Dashboard && dashboard_action.rebuild;
        if self.page == Page::Bindings {
            action.rebuild |= binding_action.rebuild;
        }
        action.window.exit |= binding_action.window.exit;
        if action.rebuild {
            self.force_root.set(true);
        }
        self.schedule(action)
    }
    fn background(&self) -> Color {
        self.theme().color(ColorRole::Background)
    }
}
impl Demo {
    fn schedule(&self, mut action: ViewAction) -> ViewAction {
        action.window.wake_at = action
            .window
            .wake_at
            .into_iter()
            .chain(self.switch_at)
            .chain(self.deadline)
            .chain(self.dashboard.response(false).window.wake_at)
            .min();
        action
    }
    fn update_shell(
        &mut self,
        event: WindowEvent,
        metrics: WindowMetrics,
        elapsed: Duration,
    ) -> ViewAction {
        match event {
            WindowEvent::Resumed => {
                println!(
                    "widget window: logical={:?}, scale={}",
                    metrics.logical_size(),
                    metrics.scale
                );
                self.deadline = self.smoke.map(|duration| elapsed + duration);
                self.switch_at = self.smoke.map(|duration| elapsed + duration / 2);
                ViewAction {
                    window: WindowAction {
                        wake_at: self.switch_at,
                        ..Default::default()
                    },
                    rebuild: false,
                }
            }
            WindowEvent::Resized | WindowEvent::ScaleChanged => {
                self.overlays.close_anchored();
                self.interactions.close_anchored();
                self.forms.apply(forms::Message::CloseDate);
                ViewAction::rebuild()
            }
            WindowEvent::CloseRequested => ViewAction::exit(),
            WindowEvent::Wake if self.deadline.is_some_and(|time| elapsed >= time) => {
                ViewAction::exit()
            }
            WindowEvent::Wake if self.switch_at.is_some_and(|time| elapsed >= time) => {
                self.switch_at = None;
                self.light = !self.light;
                self.message(Message::Navigate(Page::Overlays));
                self.bindings.component().light.set(self.light).unwrap();
                self.dashboard.light = self.light;
                self.overlays
                    .apply(overlays::Message::Dialog, &mut self.light);
                println!("widget smoke: theme switched and modal opened");
                ViewAction {
                    window: WindowAction {
                        wake_at: self.deadline,
                        ..Default::default()
                    },
                    rebuild: true,
                }
            }
            WindowEvent::Input(InputEvent::Key(input)) if input.pressed && !input.repeat => {
                if let Some(message) = (self.page == Page::Overlays)
                    .then(|| self.overlays.shortcut(&input))
                    .flatten()
                {
                    self.overlays.apply(message, &mut self.light);
                    return ViewAction::rebuild();
                }
                match input.key {
                    Key::Escape => ViewAction::exit(),
                    _ => ViewAction::default(),
                }
            }
            _ => ViewAction::default(),
        }
    }
}
#[cfg(test)]
mod tests;
