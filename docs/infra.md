# ZUI 架构与模块说明

ZUI 是面向桌面工具、编辑界面和数据可视化的 Rust 自绘 GUI 框架。应用用声明式 `View` 描述界面，运行时维护持久的控件树。布局、文字排版、渲染与原生窗口分别由适配器实现。普通应用从 `zui` 接入，框架维护者可以按下文定位实现模块。

[文档索引](README.md) · [应用开发指南](guide.md) · [内部机制与工程约束](internals.md) · [路线图与验收](roadmap.md)

## 运行流程

[Desktop::application](../crates/zui/src/desktop.rs) 接收应用状态。[应用构建器](../crates/zui/src/application.rs) 将更新和视图回调组装为 `MessageApplication`。调用 `.run()` 会启动窗口事件循环，调用 `.host()` 则把宿主交给外部驱动，用于自定义事件循环或离屏绘制。

下图展示一次输入触发重绘时的数据流。窗口驱动负责调度，控件树生成绘制命令，引擎适配器将命令绘制到窗口。

```mermaid
flowchart TD
    Window["原生窗口"] -->|winit 事件| Driver["Driver"]
    Driver -->|输入与唤醒| Host["WidgetHost"]
    Host -->|命中与事件分发| Tree["Tree"]
    Tree -->|控件动作| Host
    Host -->|消息与未处理输入| App["应用模型"]
    App -->|View 或子树更新| Host
    Host -->|协调、布局、准备| Tree
    Tree -->|控件通过 Painter 记录命令| Scene["Scene"]
    Scene -->|绘制命令和资源| Presenter["引擎适配器实现的 Presenter"]
    Driver -->|Frame 尺寸、缩放、背景色| Presenter
    Presenter -->|提交像素或 GPU 表面| Window
    Presenter -->|Presentation| Driver
```

1. **连接窗口。** [窗口事件循环](../crates/zui-desktop/src/window/runner.rs) 创建原生窗口。[Driver](../crates/zui-desktop/src/app/mod.rs) 调用 `RendererFactory::create` 为本次连接创建呈现器。断开时先释放呈现器，再释放窗口引用。重新连接时会创建新的呈现器。
2. **分发输入。** [WidgetHost](../crates/zui-desktop/src/app/widget.rs) 把输入交给 `Tree`。控件树管理命中、焦点和指针捕获。事件传播结束后，宿主把控件动作映射为应用消息，并把未处理的输入交给应用。
3. **更新界面。** 宿主合并刷新请求，按 `ViewUpdate` 更新根视图、一棵或多棵子树。[Tree](../crates/zui-core/src/tree/mod.rs) 按身份复用控件，按需执行布局、文字测量和绘制准备。[ReactiveApplication](../crates/zui-desktop/src/app/reactive.rs) 还可跟踪属性读取，让独立的 `Region` 请求局部更新。
4. **绘制和调度。** 驱动调用 `Application::draw_frame` 生成场景，再调用 `Presenter::present`。`Presented` 表示已提交，`Retry` 请求延迟重试，`Occluded` 等待窗口系统再次请求重绘。[唤醒调度](../crates/zui-desktop/src/app/wake.rs) 分别管理应用、动画和呈现重试的期限。

业务值由应用持有，悬停、按压和编辑草稿等临时状态由控件持有。应用回调可通过 `ViewContext` 查询节点身份与已提交的几何。详见[内部机制](internals.md#runtime)。

## 10 个框架 crate

| Crate | 职责与主要模块 |
| --- | --- |
| [`zui`](../crates/zui/src/lib.rs) | 应用入口，导出控件和公共接口，按特性装配桌面服务与绘制引擎。 |
| [`zui-render`](../crates/zui-render/src/lib.rs) | `types` 和 `input` 定义基础值和输入事件。`paint` 定义画刷、描边、图层、资源和场景命令。`platform` 定义窗口契约。`renderer` 管理渲染配置、帧、像素缓冲、离屏和窗口呈现接口。 |
| [`zui-core`](../crates/zui-core/src/lib.rs) | `api` 定义 View、Widget、事件、布局和文字服务契约。`tree` 管理节点、焦点、输入分发、动画和绘制缓存。可选的 `state` 管理作用域、属性和订阅。 |
| [`zui-desktop`](../crates/zui-desktop/src/lib.rs) | `app` 通过 WidgetHost 连接模型、控件树和呈现器。`window` 用 winit 驱动窗口与事件循环。`layout` 用 Taffy 计算布局，`text` 用 Parley 排版。 |
| [`zui-widgets`](../crates/zui-widgets/src/lib.rs) | 容器、表单、菜单、列表、树、表格和编辑控件。`theme` 提供语义颜色、排版角色、间距和尺寸。 |
| [`zui-extras`](../crates/zui-extras/src/lib.rs) | `charts` 通过控件主题绘制趋势图，`dashboard` 提供指标卡与面板组合。 |
| [`zui-image`](../crates/zui-image/src/lib.rs) | 在资源限制内解码 PNG，可通过 `worker` 后台解码。 |
| [`zui-render-vello`](../crates/zui-render-vello/src/lib.rs) | `common` 处理绘制指令、位图字形和重绘区域。`cpu` 和 `gpu` 分别实现软件光栅化和 GPU 绘制，可独立编译。`presenter` 将保留缓冲或 GPU 表面接入窗口。 |
| [`zui-render-skia`](../crates/zui-render-skia/src/lib.rs) | CPU 通过 `OffscreenRenderer` 输出 RGBA8 缓冲，窗口通过 `Software` 提交像素。Metal 和 OpenGL 通过 `RendererFactory` 创建原生窗口呈现器。 |
| [`zui-opengl`](../crates/zui-opengl/src/lib.rs) | 独立的可选桌面扩展。管理 OpenGL 控件的上下文和离屏帧缓冲，把回读结果转换为公共图片资源，再交给 ZUI 正常合成。 |

### 依赖方向

箭头从使用方指向依赖项。实线表示常规依赖，虚线表示可选依赖。图中列出 10 个框架 crate 之间的直接生产依赖，省略第三方库和测试依赖。`zui-opengl` 由使用嵌入式 OpenGL 控件的应用直接引入。

```mermaid
flowchart TD
    ZUI["zui"] --> Core["zui-core"]
    ZUI --> Render["zui-render"]
    ZUI --> Widgets["zui-widgets"]
    ZUI -.-> Desktop["zui-desktop"]
    ZUI -.-> Vello["zui-render-vello"]
    ZUI -.-> Skia["zui-render-skia"]
    ZUI -.-> Image["zui-image"]
    ZUI -.-> Extras["zui-extras"]
    Extras -.-> Widgets
    Extras -.-> Core
    Extras -.-> Render
    Desktop --> Core
    Desktop --> Render
    Widgets --> Core
    Widgets --> Render
    GL["zui-opengl"] --> Core
    GL --> Render
    Core --> Render
    Vello --> Image
    Vello --> Render
    Image --> Render
    Skia --> Render
```

`zui-render` 定义公共契约，`zui-core`、`zui-widgets` 和 `zui-desktop` 都不依赖具体绘制引擎。`zui` 在入口处选择实现。[依赖检查脚本](../tools/check-dependencies.py) 校验允许的依赖方向、循环依赖及不同特性组合引入的传递依赖。

## 绘制与呈现

控件通过 [Painter](../crates/zui-render/src/paint/painter.rs) 把逻辑坐标下的图元、路径、图片和已排版的字形记录到 `Scene`。[Frame](../crates/zui-render/src/target.rs) 提供目标的物理像素尺寸、缩放系数和背景色。同一份场景可以交给不同引擎，控件无需持有 GPU 上下文或原生窗口句柄。

[样式与图层](../crates/zui-render/src/paint/style.rs) 使用公共类型。Vello CPU/GPU 在[共享适配层](../crates/zui-render-vello/src/common/mod.rs)转换画刷、描边、混合与滤镜，Skia 的三个后端共用[样式转换](../crates/zui-render-skia/src/style.rs)。图层内的命令先组合，再应用滤镜、透明度和混合模式。Vello 在保留模式下按完整图层追踪变化，详见[重绘策略](internals.md#layer-damage)。用法见[绘制样式与图层](guide.md#paint-styles)。

### 内置后端

下表按 [Renderer::AVAILABLE](../crates/zui/src/render/builtin.rs) 的优先级排列。应用可用 `.renderer(Renderer::SkiaMetal)` 等方式显式选择。未指定时，`.run()` 选择当前构建中排在最前的可用实现。初始化失败会返回错误，不会自动尝试下一项。

| `zui` 特性 | `Renderer` 选项 | 窗口呈现路径 |
| --- | --- | --- |
| `gpu` | `VelloGpu` | [GpuSurface](../crates/zui-render-vello/src/gpu/surface.rs) 通过 wgpu 绘制到窗口表面。 |
| `cpu` | `VelloCpu` | [CpuPresenter](../crates/zui-render-vello/src/presenter.rs) 使用保留像素缓冲的 `RetainedCpuRenderer`，通过 `SoftwareSurface` 提交。 |
| `skia-metal` | `SkiaMetal` | 仅 macOS。[Metal 呈现器](../crates/zui-render-skia/src/metal.rs) 直接绘制到 `CAMetalLayer` 的纹理，在同一命令队列提交并呈现。 |
| `skia-opengl` | `SkiaOpenGl` | [OpenGL 呈现器](../crates/zui-render-skia/src/opengl.rs) 通过 glutin 创建桌面 OpenGL 3.3 Core 上下文，绘制到默认帧缓冲并交换前后缓冲。 |
| `skia` | `SkiaCpu` | `SkiaRenderer` 生成 RGBA8 像素，由 [Software](../crates/zui/src/render/software.rs) 交给 `SoftwareSurface` 提交。 |

三种 Skia 路径共用 [Canvas 绘制逻辑](../crates/zui-render-skia/src/lib.rs)，每帧完整重绘。Metal 和 OpenGL 通过 [Ganesh](../crates/zui-render-skia/src/gpu.rs) 包装原生绘制目标，无需将整帧读回 CPU。独立的 [zui-opengl](../crates/zui-opengl/src/lib.rs) 只负责嵌入控件，其内容会读回为图片，由当前窗口引擎合成。

### 接入其他绘制库

- **直接呈现到窗口**时，启用 `desktop`，实现 [RendererFactory 和 Presenter](../crates/zui-render/src/renderer/mod.rs)。工厂接收 `NativeWindow` 和 `RenderLimits`，呈现器消费 `Scene` 与 `Frame`。通过 `.renderer(factory)` 注入即可，无需修改内置枚举。
- **输出像素**时，实现 [OffscreenRenderer](../crates/zui-render/src/renderer/mod.rs)，由 `render` 返回 `PixelBuffer`。纯离屏调用无需窗口。需要把像素展示到桌面时，启用 `software`，用 `zui::render::Software` 包装渲染器构造函数。

## 桌面装配与功能开关

| 配置位置 | 启用范围 |
| --- | --- |
| [zui](../crates/zui/Cargo.toml) | 默认开启 `gpu` 和 `system-fonts`。只使用某个其他引擎时，关闭默认特性并启用表中对应特性。需要系统字体时另加 `system-fonts`。 |
| `zui/desktop` | 一起启用 `zui-desktop` 的 `runtime`、`layout` 和 `text`。只启用 `desktop` 时，启动窗口需要注入渲染器。 |
| [zui-desktop](../crates/zui-desktop/Cargo.toml) | `runtime` 启用应用宿主、winit 窗口和 `zui-core/state`。直接依赖此包时，`layout` 和 `text` 可各自独立启用，无需引入 winit。 |
| 桌面服务 | `software` 启用 softbuffer 软件表面。`clipboard` 让默认桌面宿主注入原生纯文本剪贴板，`clipboard-wayland` 额外启用 Wayland 支持。 |
| 应用扩展 | `charts` 导出图表，`dashboard` 进一步启用组合控件。`image` 导出 PNG 解码接口。Vello 自身也依赖 `zui-image` 来解码部分位图字形。 |

关闭 `zui-core/state` 时，`zui-render`、`zui-core`、`zui-widgets` 和 `zui-extras` 可进行 [no_std 裸机编译检查](../tools/check-mcu.py)。这项检查仅覆盖库编译，固件链接、设备绘制和内存预算需单独验证。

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
