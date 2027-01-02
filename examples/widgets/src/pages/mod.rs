//! The gallery owns navigation and theme. The two reactive pages share preview text.
pub(crate) mod basic;
mod bindings;
pub(crate) mod composition;
pub(crate) mod dashboard;
pub(crate) mod data;
pub(crate) mod forms;
pub(crate) mod interactions;
pub(crate) mod overlays;
pub(crate) mod reactive;
mod signals;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Basic,
    Forms,
    Data,
    Composition,
    Interactions,
    Overlays,
    Signals,
    Bindings,
    Dashboard,
}
impl Page {
    pub const ALL: [Self; 9] = [
        Self::Basic,
        Self::Signals,
        Self::Bindings,
        Self::Forms,
        Self::Data,
        Self::Composition,
        Self::Interactions,
        Self::Overlays,
        Self::Dashboard,
    ];
    pub fn is_reactive(self) -> bool {
        matches!(self, Self::Signals | Self::Bindings)
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Basic => "基础控件",
            Self::Forms => "表单与选择器",
            Self::Data => "树、表格与分栏",
            Self::Composition => "布局与控件联动",
            Self::Interactions => "搜索、拖动与加载",
            Self::Overlays => "菜单与弹窗",
            Self::Signals => "信号与槽",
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
            Self::Signals => "signals",
            Self::Bindings => "bindings",
            Self::Dashboard => "dashboard",
        }
    }
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.key() == key)
    }
}
