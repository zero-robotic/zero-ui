use super::bindings::status_text;
use super::*;
use std::sync::Arc;
use zui::app::reactive::ReactiveApplication;
use zui::app::{Application, ViewApplication};
use zui::platform::{InputEvent, Key, KeyInput, Modifiers};
use zui::widgets::NumericRange;
use zui_desktop::app::WidgetHost;

type Host = WidgetHost<
    ReactiveApplication<ReactivePages>,
    zui_desktop::layout::TaffyLayout,
    zui_desktop::text::ParleyText,
>;
fn metrics() -> WindowMetrics {
    WindowMetrics {
        extent: zui::types::Extent::new(640, 500),
        scale: 1.0,
        occluded: false,
    }
}
fn host() -> Host {
    let mut text = zui_desktop::text::ParleyText::default();
    let families = text
        .register_font(Arc::from(
            include_bytes!("../../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let app = ReactivePages::mount(families, Page::Bindings, None);
    WidgetHost::new(
        app,
        zui_desktop::layout::TaffyLayout::default(),
        text,
        Default::default(),
    )
    .unwrap()
}
fn key(host: &mut Host, key: Key, pressed: bool, text: Option<&str>, control: bool) {
    host.update(
        WindowEvent::Input(InputEvent::Key(KeyInput {
            key,
            pressed,
            repeat: false,
            text: text.map(str::to_owned),
            modifiers: Modifiers {
                control,
                ..Default::default()
            },
        })),
        metrics(),
        Duration::ZERO,
    )
    .unwrap();
}
fn tab(host: &mut Host) {
    key(host, Key::Tab, true, None, false);
}
fn replace(host: &mut Host, text: &str) {
    key(host, Key::Character("a".into()), true, None, true);
    key(host, Key::Character(text.into()), true, Some(text), false);
}
#[test]
fn submitted_text_changes_the_preview_on_the_other_page() {
    use zui_core::api::widget::Invalidation;

    fn preview(host: &Host) -> View {
        host.model()
            .view()
            .children
            .into_iter()
            .find(|child| child.key == Some("binding-preview".into()))
            .unwrap()
    }
    let mut host = host();
    let mut previous = preview(&host).build_widget();
    host.model().component().page.set(Page::Signals).unwrap();
    tab(&mut host);
    replace(&mut host, "自定义标题");
    key(&mut host, Key::Enter, true, None, false);
    key(&mut host, Key::Enter, false, None, false);
    host.model().component().page.set(Page::Bindings).unwrap();
    let current = preview(&host);
    assert_eq!(
        current.update_widget(&mut *previous),
        Some(Invalidation::Layout)
    );
    assert_eq!(
        current.update_widget(&mut *previous),
        Some(Invalidation::None)
    );
    assert_eq!(host.model().component().size.get(), 18.);
}

#[test]
fn controls_share_values_but_invalid_number_drafts_remain_local() {
    let mut host = host();
    tab(&mut host); // checkbox
    tab(&mut host); // slider
    key(&mut host, Key::ArrowRight, true, None, false);
    assert_eq!(host.model().component().size.get(), 19.0);
    tab(&mut host); // number editor
    replace(&mut host, "-");
    assert_eq!(host.model().component().size.get(), 19.0);
    // Rebuilding because an unrelated label changed must retain the draft.
    host.model().component().light.set(true).unwrap();
    host.update(WindowEvent::ExternalWake, metrics(), Duration::ZERO)
        .unwrap();
    key(&mut host, Key::Enter, true, None, false);
    assert_eq!(host.model().component().size.get(), 19.0);
    replace(&mut host, "2"); // Valid partial draft, not yet submitted.
    host.model().component().light.set(false).unwrap();
    host.update(WindowEvent::ExternalWake, metrics(), Duration::ZERO)
        .unwrap();
    key(&mut host, Key::End, true, None, false);
    key(
        &mut host,
        Key::Character("7".into()),
        true,
        Some("7"),
        false,
    );
    // If the rebuild had reset the draft to 19, this would submit invalid 197.
    key(&mut host, Key::Enter, true, None, false);
    assert_eq!(host.model().component().size.get(), 27.0);
    // A normal host preparation consumes the observed changes.
    key(&mut host, Key::Enter, false, None, false);
    assert!(!host.model().view_is_dirty());
}
#[test]
fn save_uses_snapshot_and_completion_updates_ui_state() {
    let mut host = host();
    host.model().component().size.set(30.0).unwrap();
    for _ in 0..4 {
        tab(&mut host);
    } // checkbox, slider, number, save
    key(&mut host, Key::Space, true, None, false);
    key(&mut host, Key::Space, false, None, false);
    assert!(host.model().component().session.is_saving());
    // Owned snapshot must be saved even if a later model change supersedes it.
    host.model().component().size.set(31.0).unwrap();
    let started = std::time::Instant::now();
    while host.model().component().session.is_saving() {
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "background save did not finish"
        );
        host.update(WindowEvent::ExternalWake, metrics(), Duration::ZERO)
            .unwrap();
        std::thread::yield_now();
    }
    assert_eq!(*host.model().component().session.confirmed(), 30.0);
    assert_eq!(host.model().component().size.get(), 31.0);
    assert!(status_text(&host.model().component().session).contains("30"));
}

#[test]
fn local_form_text_uses_ime_without_rebuilding_live_fields_and_resets_on_cancel() {
    struct Mixed {
        changes: Vec<String>,
        session: FormSession<(String, f64)>,
        form: Region,
    }
    impl Component for Mixed {
        fn view(&self) -> View {
            self.form.view()
        }
    }
    let mut desktop = zui::desktop::Desktop::default();
    let families = desktop
        .register_font(Arc::from(
            include_bytes!("../../../../../assets/fonts/NotoSansSC.ttf").as_slice(),
        ))
        .unwrap();
    let app = ReactiveApplication::new(|scope, events| {
        let session = FormSession::new(scope, (String::from("Device"), 18.0));
        let ui = ReactiveUi::new(scope, events, families);
        let name = session.field(|data| &data.0, |data| &mut data.0);
        let size = session.field(|data| &data.1, |data| &mut data.1);
        let form = ui.column([
            ui.text_input("")
                .bind(&name.local())
                .on_change(|model: &mut Mixed, text| model.changes.push(text))
                .build(),
            ui.slider(NumericRange::new(12., 48., 1.).unwrap())
                .bind(&size)
                .build(),
        ]);
        Mixed {
            session,
            form,
            changes: vec![],
        }
    });
    use zui::desktop::DesktopHost;
    let mut host = desktop.host(app).unwrap();
    let mut scene = zui::paint::Scene::new();
    fn update(host: &mut impl Application, input: InputEvent) -> zui::platform::WindowAction {
        host.update(WindowEvent::Input(input), metrics(), Duration::ZERO)
            .unwrap()
    }
    let press = |key| {
        InputEvent::Key(KeyInput {
            key,
            pressed: true,
            repeat: false,
            text: None,
            modifiers: Modifiers::default(),
        })
    };
    host.draw(&mut scene, metrics(), Duration::ZERO).unwrap();
    update(&mut host, press(Key::Tab));
    let focus = host.view_context().focused();
    update(&mut host, press(Key::End));
    update(
        &mut host,
        InputEvent::ImePreedit {
            text: "名".into(),
            cursor: Some((3, 3)),
        },
    );
    assert_eq!(host.model().component().session.draft().0, "Device");
    update(&mut host, InputEvent::ImeCommit("名".into()));
    assert_eq!(host.model().component().session.draft().0, "Device名");
    assert_eq!(host.model().component().changes, ["Device名"]);
    assert!(!host.model().view_is_dirty());
    let mut undo = KeyInput {
        key: Key::Character("z".into()),
        pressed: true,
        repeat: false,
        text: None,
        modifiers: Modifiers::default(),
    };
    undo.modifiers.control = true;
    update(&mut host, InputEvent::Key(undo));
    assert_eq!(host.model().component().session.draft().0, "Device");
    update(&mut host, InputEvent::ImeCommit("新".into()));
    assert!(!host.model().view_is_dirty());
    assert_eq!(host.view_context().focused(), focus);
    update(&mut host, press(Key::Tab));
    update(&mut host, press(Key::ArrowRight));
    assert!(host.model().view_is_dirty());
    assert_eq!(
        host.model().component().session.draft(),
        ("Device新".into(), 19.0)
    );
    host.model().component().session.cancel().unwrap();
    host.draw(&mut scene, metrics(), Duration::ZERO).unwrap();
    assert_eq!(
        host.model().component().session.draft(),
        ("Device".into(), 18.0)
    );
    assert_eq!(
        host.model().component().changes,
        ["Device名", "Device", "Device新", "Device"]
    );
    assert!(!host.model().view_is_dirty());
}
