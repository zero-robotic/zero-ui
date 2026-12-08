//! Menu, selection and dialog state and actions remain in the application layer.
use zui::api::{
    action::{ActionEvent, ActionId},
    layout::Dimension,
    view::View,
};
use zui::theme::{Theme, TypeRole};
use zui::types::{Point, Rect};
use zui::ui::{ActionRoutes, Ui};
use zui::widgets::*;
#[derive(Clone)]
pub(crate) struct State {
    open: Open,
    pub level: f64,
    pub select_anchor: Option<Rect>,
    pub status: String,
    secret: String,
    read_only: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            open: Open::None,
            level: 50.0,
            select_anchor: None,
            status: String::new(),
            secret: String::new(),
            read_only: false,
        }
    }
}
#[derive(Clone, Default)]
enum Open {
    #[default]
    None,
    Select,
    Menu {
        point: Point,
        path: Vec<MenuId>,
    },
    Dialog,
}
pub(crate) enum Message {
    Select(SelectEvent),
    Number(f64),
    InvalidNumber,
    Secret(String),
    ReadOnly(bool),
    Menu(MenuEvent),
    Context(Point),
    Dialog,
    Result(DialogResult),
    Dismiss(DismissReason),
}
impl State {
    pub fn close(&mut self) {
        self.open = Open::None;
        self.select_anchor = None;
    }

    pub fn close_anchored(&mut self) {
        if matches!(self.open, Open::Select) {
            self.open = Open::None;
        }
        self.select_anchor = None;
    }

    pub fn map(&self, e: &ActionEvent) -> Option<Message> {
        match e.action.id {
            ActionId(100) => e
                .action
                .payload::<SelectEvent>()
                .copied()
                .map(Message::Select),
            ActionId(102) => e.action.payload::<MenuEvent>().cloned().map(Message::Menu),
            ActionId(104) => e
                .action
                .payload::<DialogResult>()
                .copied()
                .map(Message::Result),
            ActionId(105) => e
                .action
                .payload::<PopupDismissed>()
                .map(|e| Message::Dismiss(e.reason)),
            ActionId(106) => e
                .action
                .payload::<ContextMenuRequested>()
                .map(|e| Message::Context(e.position)),
            _ => None,
        }
    }
    pub fn apply(&mut self, m: Message, light: &mut bool) {
        let level = &mut self.level;
        match m {
            Message::Secret(value) => self.secret = value,
            Message::ReadOnly(value) => self.read_only = value,
            Message::Select(SelectEvent::Open) => self.open = Open::Select,
            Message::Select(SelectEvent::Selected(id)) => {
                *level = id.0 as f64;
                self.open = Open::None;
                self.status = format!("下拉框设定 {}%", id.0);
            }
            Message::Number(value) => {
                *level = value;
                self.status = format!("数字输入提交 {value}%");
            }
            Message::InvalidNumber => {
                self.status = "无效数值：请输入 0～100，Enter 确认，Escape 恢复".into()
            }
            Message::Dialog => self.open = Open::Dialog,
            Message::Result(result) => {
                if result == DialogResult::Accept {
                    *level = 50.0;
                }
                self.status = format!("弹窗结果：{result:?}");
                self.open = Open::None;
            }
            Message::Menu(MenuEvent::Open(_)) => {
                self.open = Open::Menu {
                    point: Point::new(220.0, 68.0),
                    path: Vec::new(),
                }
            }
            Message::Menu(MenuEvent::OpenPath(path)) => {
                if let Open::Menu { path: p, .. } = &mut self.open {
                    *p = path;
                }
            }
            Message::Menu(MenuEvent::Back) => {
                if let Open::Menu { path, .. } = &mut self.open {
                    path.pop();
                }
            }
            Message::Menu(MenuEvent::Selected(id)) => {
                match id.0 {
                    1 => *level = 25.0,
                    2 => *light = !*light,
                    4 => *level = 100.0,
                    _ => {}
                }
                self.status = format!("执行菜单命令 {}", id.0);
                self.open = Open::None;
            }
            Message::Context(point) => {
                self.open = Open::Menu {
                    point,
                    path: Vec::new(),
                }
            }
            Message::Dismiss(reason) => {
                if reason == DismissReason::Escape
                    && let Open::Menu { path, .. } = &mut self.open
                    && !path.is_empty()
                {
                    path.pop();
                    return;
                }
                self.open = Open::None;
            }
        }
    }
    fn select(&self, theme: &Theme, f: &[String]) -> SelectView {
        let level = self.level;
        let mut select = SelectView::themed(
            theme,
            [25, 50, 75]
                .into_iter()
                .map(|v| ListItem::new(ListItemId(v), format!("预设 {v}%")))
                .collect(),
            [25, 50, 75]
                .into_iter()
                .find(|v| *v as f64 == level)
                .map(ListItemId),
            f.to_vec(),
            ActionId(100),
        );
        select.placeholder = format!("自定义 {level:.0}%");
        select
    }
    pub fn controls<M: 'static>(&self, ui: &Ui<'_, M>, emit: fn(Message) -> M) -> View {
        let theme = ui.theme();
        let f = ui.font_families();
        let level = self.level;
        let fixed = |mut view: View, width| {
            view.style.width = Dimension::Length(width);
            view.style.height = Dimension::Length(44.0);
            view
        };
        let number = ui.route_actions(
            |action| {
                let mut number = NumberInputView::themed(
                    theme,
                    level,
                    NumericRange::new(0.0, 100.0, 5.0).unwrap(),
                    f.to_vec(),
                    action,
                );
                number.precision = 0;
                number.editor.placeholder = "0～100".into();
                View::new(number).keyed("number-input")
            },
            ActionRoutes::default()
                .on(move |event: &NumberChanged| emit(Message::Number(event.value)))
                .on(move |_: &NumberRejected| emit(Message::InvalidNumber)),
        );
        let secret = ui
            .control(|action| {
                let mut secret =
                    TextInputView::themed(theme, self.secret.clone(), f.to_vec(), action);
                secret.password = true;
                secret.read_only = self.read_only;
                secret.placeholder = "密码：按字素掩码，禁止复制和剪切".into();
                secret
            })
            .on_value(move |secret| emit(Message::Secret(secret)));
        let menu_bar = MenuBarView::themed(
            theme,
            vec![MenuItem::new(MenuId(0), "菜单 / 右键菜单")],
            f.to_vec(),
            ActionId(102),
        )
        .build();
        let dialog = ui
            .control(|action| ButtonView::themed(theme, "打开确认弹窗", f.to_vec(), action))
            .keyed("dialog-trigger")
            .on(move |_| emit(Message::Dialog));
        let tools = row([
            fixed(self.select(theme, f).build().keyed("preset-select"), 180.0),
            fixed(menu_bar.keyed("menu-trigger"), 180.0),
            fixed(dialog, 160.0),
            fixed(number, 160.0),
        ])
        .wrap(true)
        .gap_xy(16.0, 12.0)
        .build();
        let read_only = ui
            .control(|action| {
                CheckBoxView::themed(
                    theme,
                    "只读密码输入",
                    f.to_vec(),
                    if self.read_only {
                        CheckState::Checked
                    } else {
                        CheckState::Unchecked
                    },
                    action,
                )
            })
            .on_value(move |state| emit(Message::ReadOnly(state == CheckState::Checked)));
        let inputs = row([fixed(secret, 360.0), read_only])
            .wrap(true)
            .gap_xy(16.0, 12.0)
            .build();
        let help = format!(
            "数字 Enter 提交 / Escape 撤销；右键或 Shift+F10 打开菜单；Ctrl+Shift+R 设为 25%。{}",
            self.status
        );
        column([tools, inputs, ui.label(help, TypeRole::Caption)])
            .padding(24.0)
            .gap_xy(0.0, 10.0)
            .style(|s| s.shrink = 0.0)
            .build()
    }
    fn menu(theme: &Theme, f: &[String]) -> MenuView {
        let mut preset = MenuItem::new(MenuId(1), "设置为 25%");
        preset.shortcut_label = Some("Ctrl+Shift+R".into());
        preset.shortcut = Some(MenuShortcut {
            key: zui::api::event::Key::Character("R".into()),
            modifiers: zui::api::event::Modifiers {
                control: true,
                shift: true,
                ..Default::default()
            },
        });
        let mut interactions = MenuItem::new(MenuId(3), "更多操作");
        interactions.children = vec![MenuItem::new(MenuId(4), "设置为 100%")];
        let mut disabled = MenuItem::new(MenuId(5), "不可用命令");
        disabled.disabled = true;
        MenuView::themed(
            theme,
            vec![
                preset,
                MenuItem::new(MenuId(2), "切换主题"),
                interactions,
                disabled,
            ],
            f.to_vec(),
            ActionId(102),
        )
    }
    pub fn shortcut(&self, key: &zui::api::event::KeyInput) -> Option<Message> {
        Self::menu(&Theme::dashboard(), &[])
            .resolve_shortcut(key)
            .map(|id| Message::Menu(MenuEvent::Selected(id)))
    }
    pub fn overlay(&self, theme: &Theme, f: &[String]) -> Option<View> {
        let view = match &self.open {
            Open::None => return None,
            Open::Select => self
                .select(theme, f)
                .popup(self.select_anchor?, 180.0, ActionId(105)),
            Open::Dialog => {
                let message = "确认后所有数值控件和进度展示恢复为 50%。取消或 Escape 保持原值。";
                MessageBoxView::themed(
                    theme,
                    "恢复默认设定？",
                    message,
                    f.to_vec(),
                    ActionId(104),
                    ActionId(105),
                )
                .build()
            }
            Open::Menu { point, path } => {
                let mut menu = Self::menu(theme, f);
                menu.open_path = path.clone();
                menu.popup(PopupPlacement::Point(*point), ActionId(105))
                    .unwrap()
            }
        };
        Some(view)
    }
}
