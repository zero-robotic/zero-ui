//! Each page owns its demo state; only navigation and theme belong to the shell.
pub(crate) mod basic;
pub(crate) mod bindings;
pub(crate) mod composition;
pub(crate) mod dashboard;
pub(crate) mod data;
pub(crate) mod forms;
pub(crate) mod interactions;
pub(crate) mod overlays;

use zui::{api::action::ActionEvent, widgets::ButtonActivated};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Basic,
    Forms,
    Data,
    Composition,
    Interactions,
    Overlays,
    Bindings,
    Dashboard,
}
impl Page {
    pub const ALL: [Self; 8] = [
        Self::Basic,
        Self::Forms,
        Self::Data,
        Self::Composition,
        Self::Interactions,
        Self::Overlays,
        Self::Bindings,
        Self::Dashboard,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Basic => "基础控件",
            Self::Forms => "表单与选择器",
            Self::Data => "树、表格与分栏",
            Self::Composition => "布局与控件联动",
            Self::Interactions => "搜索、拖动与加载",
            Self::Overlays => "菜单与弹窗",
            Self::Bindings => "状态与绑定",
            Self::Dashboard => "图表与监控",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Basic => "basic",
            Self::Forms => "forms",
            Self::Data => "data",
            Self::Composition => "composition",
            Self::Interactions => "interactions",
            Self::Overlays => "overlays",
            Self::Bindings => "bindings",
            Self::Dashboard => "dashboard",
        }
    }
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.key() == key)
    }
    pub fn from_action(event: &ActionEvent) -> Option<Self> {
        event.action.payload::<ButtonActivated>()?;
        Self::ALL
            .iter()
            .copied()
            .enumerate()
            .find_map(|(i, page)| (event.action.id.0 == 900 + i as u64).then_some(page))
    }
}
