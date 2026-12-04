# 统一应用入口

`zui` 面向业务项目，重导出已有 crate 的公开接口并提供默认桌面装配。它不复制类型或控件实现；底层 crate 不依赖 `zui`，自定义平台和服务仍可独立使用底层接口。

## 引入

```toml
[dependencies]
zui = { git = "https://github.com/zero-robotic/zero-ui.git", default-features = false, features = ["cpu", "system-fonts", "clipboard"] }
```

本地开发可将 `git` 换为 `path = "/path/to/zui/crates/zui"`。Git 使用方应在团队中固定 revision 并提交 Cargo.lock。默认特性只有 `gpu` 和 `system-fonts`，不同时编译两种渲染器。

| 特性 | 能力 |
| --- | --- |
| `desktop` | winit 窗口、应用宿主、Taffy 布局与 Parley 文字；不选择渲染器 |
| `cpu` | desktop 与 CPU 渲染/软件呈现 |
| `gpu` | desktop 与 GPU 渲染 |
| `system-fonts` | desktop 与系统字体发现；关闭时自行注册字体 |
| `clipboard` | desktop 与原生纯文本剪贴板；Desktop.host 自动注入 |
| `clipboard-wayland` | clipboard 与 Wayland data-control 支持 |
| `image` | 公开 `zui::image` 图片解码接口 |
| `charts` | 公开 `zui::extras` 图表能力 |
| `dashboard` | charts 与大屏组合控件 |

无默认特性、也未选择 desktop 时，只有公共契约、核心、绘制描述、主题及控件，不引入窗口、文字实现或渲染器；这不是对整个入口的 no_std 承诺。仅开启 desktop 或 system-fonts 不足以呈现窗口，运行应用还需启用 cpu 或 gpu。

CPU-only 不引入 wgpu/GPU 渲染器，GPU-only 不引入 CPU 渲染器。注意 Cargo 特性会在同一依赖图中合并：其他依赖若开启 GPU，单处 `default-features = false` 无法关闭它。image 关闭只隐藏入口的图片解码 API；渲染器目前仍通过 zui-vello 引入 zui-image，用于位图字形处理，因此不能声称关闭 image 就消除 PNG 依赖。

## 使用

```rust,ignore
use zui::prelude::*;
use zui::app::reactive::ReactiveApplication;
use zui::widgets::{ButtonView, TextView, column};

let mut desktop = Desktop::default();
let families = desktop.text_mut().resolve_families(&[])?; // system-fonts
let model = ReactiveApplication::new(|scope, events| {
    Counter::create(scope, events, families) // 业务组件
});
desktop.run(WindowConfig::default(), Backend::default(), model)?;
```

完整可运行组件见 `examples/minimal`，其生产和测试依赖都只有 `zui`。Desktop 持有自己的文字服务，没有全局字体或隐式服务查找。关闭系统字体时通过 `desktop.text_mut().register_font(...)` 注册字体。`with_limits` 设置树预算，`host` 返回公开 WidgetHost，允许继续配置；需替换布局或文字引擎时直接使用 `zui::app::WidgetHost::new`。

常用入口：`zui::api`、`types`、`paint`、`platform`、`core`、`theme`、`widgets`；desktop 下提供 `app`、`layout`、`text`。小型 prelude 只包含 View、ActionId、常用几何/样式值、WindowConfig，以及 desktop 下的应用契约和 Desktop。控件及响应式状态显式从各模块导入，避免大型通配符导出。

## 验证

```sh
cargo test -p minimal --no-default-features --features cpu
cargo check -p zui --no-default-features
cargo check -p zui --all-features
python3 tools/check-dependencies.py
```

依赖检查持续约束：minimal 仅依赖 zui、底层不反向依赖入口、无特性入口不拉入桌面实现、CPU/GPU 隔离、默认入口不启用 CPU/剪贴板/扩展、剪贴板按需启用。统一入口减少调用方的依赖声明；实际构建规模由所选特性和整个项目的特性合并结果决定。
