//! One reactive host keeps both pages alive across gallery navigation.
use super::{Page, bindings, signals};
use std::time::Duration;
use zui::api::view::View;
use zui::app::{
    ViewAction,
    reactive::{Component, FormField, FormSession, ReactiveApplication, Region, Tasks},
    state::Property,
};
use zui::platform::{WindowEvent, WindowMetrics};
use zui::theme::Theme;
use zui::ui::ReactiveUi;

pub(crate) struct ReactivePages {
    pub(crate) light: Property<bool>,
    size: FormField<f64, f64>,
    session: FormSession<f64>,
    tasks: Tasks<Self>,
    form: Region,
    signals: Region,
    pub(crate) page: Property<Page>,
    smoke: Option<Duration>,
    deadline: Option<Duration>,
    external_completion: bool,
}
impl ReactivePages {
    #[cfg(test)]
    pub(crate) fn values(&self) -> (f64, f64, bool) {
        (
            self.size.get(),
            *self.session.confirmed(),
            self.session.is_saving(),
        )
    }

    pub(crate) fn mount(
        families: Vec<String>,
        page: Page,
        smoke: Option<Duration>,
    ) -> ReactiveApplication<Self> {
        ReactiveApplication::new(|scope, events| {
            let light = scope.property(false);
            let session = FormSession::new(scope, 18.0);
            let size = session.field(|size| size, |size| size);
            let appearance = light.clone();
            let ui = ReactiveUi::new(scope, events, families).with_theme(move || {
                if appearance.get() {
                    Theme::desktop_light()
                } else {
                    Theme::desktop_dark()
                }
            });
            let sample = ui.state("共享字号 · Shared font size".to_owned());
            let signals = signals::view(&ui, &sample);
            let form = bindings::view(&ui, &session, &size, &sample, Self::save);
            Self {
                light,
                size,
                session,
                tasks: events.tasks().clone(),
                form,
                signals,
                page: ui.state(page),
                smoke: smoke.filter(|_| page == Page::Bindings),
                deadline: None,
                external_completion: false,
            }
        })
    }
    fn save(&mut self) {
        if !self.session.is_dirty() {
            return;
        }
        // The sample persists to memory. A business worker can replace the
        // final closure with its persistence service.
        self.session
            .save(&self.tasks, |model| &model.session, |_| Ok(()), |_| Ok(()))
            .unwrap();
    }
}

impl Component for ReactivePages {
    fn view(&self) -> View {
        match self.page.get() {
            Page::Signals => self.signals.view(),
            Page::Bindings => self.form.view(),
            _ => unreachable!("only reactive pages are mounted here"),
        }
    }
    fn update(&mut self, event: WindowEvent, _: WindowMetrics, elapsed: Duration) -> ViewAction {
        if event == WindowEvent::ExternalWake
            && !self.session.is_saving()
            && *self.session.confirmed() == 24.0
        {
            self.external_completion = true;
        }
        if self.deadline.is_some_and(|deadline| elapsed >= deadline) {
            assert!(
                self.external_completion,
                "background completion did not externally wake the UI"
            );
        }
        if event == WindowEvent::CloseRequested
            || (self.deadline.is_some_and(|deadline| elapsed >= deadline))
        {
            return ViewAction::exit();
        }
        if let Some(duration) = self.smoke.filter(|_| event == WindowEvent::Resumed) {
            self.deadline = Some(elapsed + duration);
            self.size.set(24.0).unwrap();
            self.save();
            return ViewAction {
                window: zui::platform::WindowAction {
                    wake_at: self.deadline,
                    ..Default::default()
                },
                ..Default::default()
            };
        }
        ViewAction::default()
    }
}

#[cfg(test)]
mod tests;
