# ZUI 架构与模块说明

ZUI 是面向桌面工具、编辑界面和数据可视化的 Rust 自绘 GUI 框架。应用用声明式 `View` 描述界面，运行时维护持久的控件树。布局、文字排版、渲染与原生窗口分别由适配器实现。普通应用从 `zui` 接入，框架维护者可以按下文定位实现模块。

[文档索引](README.md) · [应用开发指南](guide.md) · [内部机制与工程约束](internals.md) · [路线图与验收](roadmap.md)

## 运行流程

```mermaid
flowchart TD
    App["应用模型与组件状态"] --> View["View：声明界面"]
    View --> Host["WidgetHost：准备并提交"]
    Host --> Tree["Tree：协调、布局与控件准备"]
    Tree --> Scene["Scene：绘制命令和资源"]
    Scene --> Adapter["zui-render · Presenter"]
    Adapter --> Render["Vello、Skia 或外部绘制引擎"]
    Render --> Window["原生窗口"]
    Window -->|输入、尺寸、唤醒| Host
    Host -->|路由控件输入| Tree
    Tree -->|控件动作| Host
    Host -->|消息、未处理输入| App
```

图中箭头表示运行时的数据流。静态依赖通过公开契约连接，窗口后端和渲染器无需了解具体控件或业务模型。实际依赖见各 crate 的 `Cargo.toml`，允许的依赖方向和特性隔离由 [依赖检查脚本](../tools/check-dependencies.py) 约束。

1. **生成界面描述。** 应用模型生成 `View`。需要响应式绑定时，`ReactiveApplication` 跟踪属性读取，并可以让独立的 `Region` 请求局部更新。
2. **协调与准备。** `WidgetHost` 合并刷新请求，`Tree` 按节点身份复用、创建或卸载控件。布局引擎计算几何，文字服务负责测量和排版，控件基于最终尺寸完成准备。
3. **生成并呈现帧。** 控件通过 `Painter` 生成 `Scene`。CPU 和 GPU 后端消费同一种场景格式，分别由软件表面和 GPU 表面完成窗口呈现。
4. **处理输入与定时。** 窗口后端把原生事件交给宿主，核心负责命中、焦点、指针捕获和控件事件分发。宿主把控件动作交回应用，并分别管理业务唤醒、控件动画和呈现重试的期限。没有刷新和定时工作时，窗口等待事件。

业务确认值由应用持有，悬停、按压和编辑草稿等临时交互状态由控件持有，节点身份、焦点和捕获由 `Tree` 管理。应用回调通过 `ViewContext` 读取节点与已提交的几何。身份复用、失效传播和事件顺序的细节见[内部机制](internals.md#runtime)。

## 入口、宿主与控件

| Crate | 职责与主要模块 |
| --- | --- |
| [`zui`](../crates/zui/src/lib.rs) | 面向业务应用的公开入口。通过显式清单导出应用契约、控件、主题和绘制接口。`desktop` 负责默认桌面装配、字体注册和启动。 |
| [`zui-app`](../crates/zui-app/src/lib.rs) | 连接模型、控件树、服务与窗口。`widget` 实现 `WidgetHost`；`reactive` 处理状态绑定、局部刷新和后台结果；`context` 提供只读查询；`wake` 和 `ime` 处理定时和输入法，窗口驱动调用注入的 `Presenter` 提交帧；`clipboard` 和 `refresh` 提供桌面剪贴板和刷新计时。 |
| [`zui-core`](../crates/zui-core/src/lib.rs) | 保留式控件树的运行时。`tree`、`reconcile` 管理节点与生命周期；`event`、`focus`、`reveal` 处理输入路由和焦点显露；`geometry`、`presentation`、`paint_cache` 管理布局提交、坐标快照和场景缓存；`animation` 推进控件定时。 |
| [`zui-state`](../crates/zui-state/src/lib.rs) | 提供作用域、属性、派生值和读取依赖追踪。状态与订阅具有明确的生命周期，由上层应用装配使用。 |
| [`zui-widgets`](../crates/zui-widgets/src/lib.rs) | 实现布局容器、表单、菜单与弹层、列表、树、数据表格、纯文本和富文本等标准控件。`edit`、`rich_edit` 负责编辑数据与操作，`virtualization` 负责尺寸索引与可见范围，`appearance` 集中解析常见控件外观。 |
| [`zui-extras`](../crates/zui-extras/src/lib.rs) | 可选业务组件。`charts` 提供趋势图及历史序列，`dashboard` 提供指标卡与面板组合。采样、网络和刷新策略由应用决定。 |

## 基础类型与公共契约

| Crate | 职责与主要模块 |
| --- | --- |
| [`zui-types`](../crates/zui-types/src/lib.rs) | 基础值类型，包括点、尺寸、矩形、仿射变换、像素尺寸、颜色和节点 ID。 |
| [`zui-input`](../crates/zui-input/src/lib.rs) | 统一描述键盘、指针、滚轮、触摸和 IME 输入，供平台和控件共同使用。 |
| [`zui-api`](../crates/zui-api/src/lib.rs) | 定义 `View`、`Widget`、动作、事件、布局、文字和剪贴板契约，是标准控件、自定义控件与运行时之间的接口。 |
| [`zui-theme`](../crates/zui-theme/src/lib.rs) | 提供语义颜色、排版角色、间距和控件度量，供控件构建样式时使用。 |
| [`zui-paint`](../crates/zui-paint/src/lib.rs) | 定义 `Painter`、`Scene`、路径、图片和字形资源，以及帧、像素缓冲和离屏渲染契约。 |
| [`zui-platform`](../crates/zui-platform/src/lib.rs) | 定义窗口配置、窗口事件、尺寸与 DPI、原生窗口、唤醒和像素呈现契约。 |

## 布局、文字、渲染与窗口适配

| Crate | 职责与主要模块 |
| --- | --- |
| [`zui-layout`](../crates/zui-layout/src/lib.rs) | 把公共布局契约适配到 Taffy，计算 Flex、Grid 等布局，维护计算缓存并在校验后提交几何。 |
| [`zui-text`](../crates/zui-text/src/lib.rs) | 通过 Parley 实现文字测量、整形和排版，提供光标、选区与命中几何，管理字体、系统字体来源和富文本段落缓存。 |
| [`zui-image`](../crates/zui-image/src/lib.rs) | 将受预算限制的 PNG 字节解码为公共图片资源。`worker` 特性提供有界后台解码。 |
| [`zui-render`](../crates/zui-render/src/lib.rs) | 定义窗口渲染接口 `RendererFactory`、`Presenter` 和呈现结果 `Presentation`。仅依赖 `zui-paint` 和 `zui-platform`。 |
| [`zui-render-vello`](../crates/zui-render-vello/src/lib.rs) | `common` 处理绘制指令、位图字形和重绘区域。`cpu` 和 `gpu` 分别实现软件光栅化和 GPU 绘制，可独立编译。`presenter` 将保留缓冲或 GPU 表面接入窗口。 |
| [`zui-render-skia`](../crates/zui-render-skia/src/lib.rs) | CPU 通过 `OffscreenRenderer` 输出 RGBA8 缓冲，窗口通过 `Software` 提交像素。Metal 和 OpenGL 通过 `RendererFactory` 创建原生窗口呈现器。 |
| [`zui-backend-winit`](../crates/zui-backend-winit/src/lib.rs) | 用 winit 实现桌面事件循环、窗口生命周期、原生输入和唤醒；软件呈现通过 softbuffer 提交 CPU 像素。 |
| [`zui-opengl`](../crates/zui-opengl/src/lib.rs) | 独立的可选桌面扩展。管理 OpenGL 控件的上下文和离屏帧缓冲，把回读结果转换为公共图片资源，再交给 ZUI 正常合成。 |

## 桌面装配与功能开关

[桌面装配入口](../crates/zui/src/render/builtin.rs)根据 Cargo 特性公开可用的 `Renderer` 选项，并为每次窗口连接创建呈现器。应用也能用 `.renderer(factory)` 注入自己的实现。下图的箭头表示依赖方向。

```mermaid
flowchart TD
    ZUI["zui · 选择引擎"] --> App["zui-app · 窗口驱动"]
    ZUI --> Vello["zui-render-vello"]
    ZUI --> Skia["zui-render-skia"]
    ZUI --> SW["zui::render::Software"]
    App --> Contract["zui-render · 窗口渲染接口"]
    Vello --> Contract
    SW --> Contract
    SW --> Paint["zui-paint · Scene 和 OffscreenRenderer"]
    Contract --> Paint
    Skia --> Paint
    Skia -.-> Contract
    Vello --> Paint
```

- **默认入口。** `zui` 默认启用 GPU 和系统字体。只需软件渲染时，关闭默认特性并启用 `cpu` 或 `skia`；如需系统字体或原生纯文本剪贴板，再加上对应特性。
- **可选能力。** `clipboard` 由默认桌面装配注入原生纯文本剪贴板，`clipboard-wayland` 增加 Wayland 支持。图表、大屏和业务侧 PNG 解码通过 `charts`、`dashboard` 和 `image` 导出。渲染器仍使用 PNG 解码部分位图字形。
- **扩展边界。** 自定义控件可以通过 `zui::api` 和 `zui::paint` 实现。替换布局、文字或窗口适配器时，显式依赖对应底层 crate。可移植模块的编译检查与嵌入式整机适配分开验收。

具体配置见[功能开关与启动](guide.md#entry)，平台支持和实机验证范围见[路线图](roadmap.md#acceptance)。

## 示例、工具与资源

| 目录 | 用途 |
| --- | --- |
| [`examples/`](../examples/README.md) | `minimal` 演示最小应用，`widgets` 展示标准控件和数据监控，`rich-editor` 演示富文本与 Markdown 投影，`custom-widget` 和 `opengl` 展示两种扩展方式。 |
| [`tools/render-check/`](../tools/render-check) | 离屏预览和渲染回归，验证图元、文本、控件和重绘结果。 |
| [`tools/window-check/`](../tools/window-check) | 原生窗口演示、宿主交互回归和刷新性能基准。 |
| [`tools/`](../tools/README.md) | 依赖规则、裸机编译检查和基准结果比较脚本。 |
| [`assets/`](../assets) | 示例与测试所用字体及项目预览图。 |
| [`.github/workflows/`](../.github/workflows) | 格式、编译、测试、依赖规则和静态检查的 CI 配置。 |
