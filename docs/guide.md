# 应用开发指南

[文档索引](README.md) · [内部机制](internals.md) · [路线图](roadmap.md)

本文说明应用接入和关键交互规则。完整参数查源码中的 rustdoc，运行示例查 [examples](../examples/README.md)。代码片段省略了业务模型及错误处理，不是独立程序。

## 导航

- [依赖与启动](#entry)
- [选择绘制引擎](#renderers)
- [状态、事件与后台任务](#state)
- [多页面导航和状态共享](#pages)
- [布局与滚动](#layout)
- [虚拟列表](#virtual-list)
- [控件选择与交互](#controls)
- [纯文本与草稿](#text-input)
- [富文本编辑](#rich-text)
- [主题与图标](#appearance)
- [图片与自定义绘制](#graphics)
- [图表与大屏](#extras)
- [宿主、焦点与窗口](#host)
- [运行与验证入口](#examples)

<a id="entry"></a>

## 统一应用入口

`zui` 面向业务项目，重导出已有 crate 的公开接口并提供默认桌面装配。它不复制类型或控件实现；底层 crate 不依赖 `zui`，自定义平台和服务仍可独立使用底层接口。

### 引入

```toml
[dependencies]
zui = { git = "https://github.com/zero-robotic/zero-ui.git", default-features = false, features = ["cpu", "system-fonts", "clipboard"] }
```

本地开发可将 `git` 换为 `path = "/path/to/zui/crates/zui"`。Git 使用方应在团队中固定 revision 并提交 Cargo.lock。默认特性只有 `gpu` 和 `system-fonts`，仅编译 Vello GPU。

| 特性 | 能力 |
| --- | --- |
| `desktop` | winit 窗口、应用宿主、Taffy 布局与 Parley 文字；不选择渲染器 |
| `software` | desktop 与软件窗口表面，可接入输出像素缓冲的外部引擎 |
| `cpu` | desktop 与内置 Vello CPU 渲染和软件呈现 |
| `gpu` | desktop 与 Vello GPU 渲染 |
| `skia` | Skia CPU 光栅化、软件窗口呈现和离屏输出 |
| `skia-metal` | Skia Metal 窗口渲染（仅 macOS） |
| `skia-opengl` | Skia OpenGL 窗口渲染（桌面 OpenGL 3.3 Core） |
| `system-fonts` | desktop 与系统字体发现；关闭时自行注册字体 |
| `clipboard` | desktop 与原生纯文本剪贴板；Desktop.host 自动注入 |
| `clipboard-wayland` | clipboard 与 Wayland data-control 支持 |
| `image` | 公开 `zui::image` 图片解码接口 |
| `charts` | 公开 `zui::extras` 图表能力 |
| `dashboard` | charts 与大屏组合控件 |

关闭默认特性后，`zui` 仍提供核心契约、绘制描述、主题和控件。仅启用 `desktop` 或 `software` 时，需要自行注入绘制引擎才能启动窗口。直接使用底层库和 `no_std` 的范围见[桌面装配与功能开关](infra.md#桌面装配与功能开关)。

Cargo 会合并依赖图中同一个包启用的特性。单独启用 `cpu` 不引入 wgpu，单独启用 `gpu` 不引入 Vello CPU，单独启用 Skia 后端无需 Vello。若其他依赖启用了额外后端，当前依赖上的 `default-features = false` 无法关闭它们。关闭 `image` 会隐藏入口的图片解码 API，Vello 仍依赖 PNG 解码来处理部分位图字形。

### 使用

```rust,ignore
use zui::prelude::*;

#[derive(Clone, Copy)]
struct Increment;

Desktop::application(0_u64)
    .title("计数器")
    .update(|count, Increment| *count = count.saturating_add(1))
    .view(|count, ui| ui.button(format!("计数：{count}"), Increment))
    .run()?;
```

上例演示消息驱动。使用局部状态和点击回调的计数器见 [minimal](../examples/minimal/README.md)。`Desktop::application` 持有自己的文字服务，开启系统字体后自动选择字体族，应用也可用 `.font(bytes)?` 加载自带字体。`.host()` 可用于离屏绘制、自定义驱动和只读界面查询。`Desktop::host` 与 `Desktop::with_limits` 仍可用于手动装配宿主及设置树预算。

常用入口包括 `zui::api`、`types`、`paint`、`platform`、`theme`、`widgets`。开启 desktop 后使用 `app` 和 `desktop`，应用回调通过 `ViewContext` 查询节点身份和几何。需要自行管理控件树或替换布局、文字引擎时，显式依赖相应的底层 crate，例如 `zui_desktop::app::WidgetHost` 和 `zui_core::tree::Tree`。

<a id="renderers"></a>

### 选择绘制引擎

用 Cargo 特性决定要编译哪些引擎，再通过 `.renderer(factory)` 选择当前窗口使用的实现。未指定时，`.run()` 使用 `Renderer::preferred()` 返回的首个已编译后端。初始化失败会返回错误。可用选项和顺序见[内置后端](infra.md#内置后端)。调用 `.host()` 时由外部驱动负责呈现。

`minimal` 等示例使用 `Renderer::from_args` 解析第一个位置参数。应用也可以在 `main` 中读取参数并传给构建器。

```rust,ignore
use zui::{desktop::Desktop, render::Renderer};

let mut args = std::env::args().skip(1).peekable();
let renderer = Renderer::from_args(&mut args)?;
Desktop::application(())
    .renderer(renderer)
    .update(|_, ()| {})
    .view(|_, ui| ui.text("ZUI"))
    .run()?;
```

**使用 Skia**。在依赖设置中关闭默认特性，启用所需后端和字体，例如 `["skia-opengl", "system-fonts"]`。首次构建需要获取 rust-skia 的原生库。前三条命令各启用一个后端，最后一条同时编译 Skia CPU 和 OpenGL，并在启动时选择 CPU。

```sh
cargo run -p widgets --locked --no-default-features --features skia
# 仅 macOS
cargo run -p widgets --locked --no-default-features --features skia-metal
cargo run -p widgets --locked --no-default-features --features skia-opengl
cargo run -p widgets --locked --no-default-features --features skia,skia-opengl -- skia
```

应用可在 `Desktop::application(state)` 后添加 `.renderer(Renderer::SkiaMetal)` 或 `.renderer(Renderer::SkiaOpenGl)`。两者每帧直接重绘整个窗口，无需把画面读回 CPU。`skia-opengl` 控制整窗绘制，与嵌入 OpenGL 控件的 `zui-opengl` 相互独立。

启用 `skia` 后，软件窗口使用 `Renderer::SkiaCpu`，离屏绘制使用 `zui::render::SkiaRenderer::new(limits)` 并调用 `OffscreenRenderer::render`。macOS 的 Skia 原生库包含 Metal 支持，CPU 路径不会创建 Metal 上下文。

**单独使用离屏适配器**。无需启动窗口时，可直接依赖 `zui-render-skia`，或为 `zui-render-vello` 关闭默认特性并启用 `cpu` 或 `gpu`。三个实现 `SkiaRenderer`、`CpuRenderer` 和 `GpuRenderer` 均接受同一份 `Scene` 和 `Frame`。窗口应用仍从 `zui::render` 选择引擎。

### 渲染配置

在 `Desktop::application(state)` 后调用 `.render_limits(limits)`，窗口每次连接时都使用该配置。手动实现 `Application` 或 `ViewApplication` 时可重写 `render_limits()`。

```rust
use zui::render::RenderLimits;

let limits = RenderLimits {
    max_pixels: 3840 * 2160,
    max_scope_depth: 32,
    ..Default::default()
};
```

Vello 默认用占位符处理可恢复的位图字形错误。直接使用 Vello 渲染器时，可调用 `set_glyph_error_policy(zui_render_vello::GlyphErrorPolicy::Strict)`，并用 `glyph_preparation_stats()` 查询最近一次成功准备的场景。严格模式下，损坏的位图返回 `InvalidFont`，资源超限返回 `SceneTooComplex`。

### 接入其他绘制库

控件通过 `Painter` 生成 `Scene`。适配器按顺序读取 `scene.commands()` 中的 `zui::paint::Command`，并使用 `Frame` 中的尺寸、缩放和背景色绘制。

**直接绘制到窗口**。关闭默认特性并启用 `desktop`。实现 [RendererFactory 和 Presenter](../crates/zui-render/src/renderer/mod.rs)。窗口连接或恢复时，工厂用传入的窗口和 `RenderLimits` 创建新的呈现器。默认只接收完整场景。能保留目标时可通过 `Presenter::supports_updates` 开启局部提交，按 `present` 的 `FrameDamage` 参数重绘指定物理区域，空区域沿用上一帧。每次提交时，呈现器校验 `Frame` 和 `Scene`，将逻辑坐标按 `frame.scale` 缩放一次，绘制到 `frame.extent` 指定的物理表面。返回 `Presentation::Presented` 表示成功，`Retry` 请求延迟重绘，`Occluded` 等待窗口再次请求重绘。窗口断开时驱动先释放呈现器。可参考[内置后端](../crates/zui/src/render/builtin.rs)。

**输出像素缓冲**。关闭默认特性并启用 `software`。引擎实现 `zui::render::OffscreenRenderer`，返回与帧尺寸一致的预乘 RGBA8 缓冲。`Software` 负责校验和窗口提交。下面的函数接受任意兼容引擎的构造函数。

```rust
use zui::desktop::Desktop;
use zui::render::{OffscreenRenderer, RenderError, RenderLimits, Software};

fn run<R: OffscreenRenderer + 'static>(
    create: impl Fn(RenderLimits) -> Result<R, RenderError> + 'static,
) -> Result<(), Box<dyn std::error::Error>> {
    Desktop::application(())
        .renderer(Software(create))
        .update(|_, ()| {})
        .view(|_, ui| ui.text("ZUI"))
        .run()
}
```

需要系统字体时额外启用 `system-fonts`，也可通过 `.font(bytes)?` 注册字体。已有 `ViewApplication` 可调用 `Desktop::run`，已有 `Application` 可调用 `zui::app::run`。两者都接收 `&dyn RendererFactory`，允许复用带配置的工厂。

<a id="state"></a>

## 应用状态与绑定

`Desktop::application` 适用于普通 Rust 状态和类型化消息。收到消息后，宿主从当前状态重新描述界面，保留式控件树继续复用原有节点及其本地状态。需要共享字段、派生值、局部刷新或后台任务时，可用 `ReactiveApplication`、`Scope`、`Events` 和 `Region`。

### 从控件联动开始

音量滑块、输入框和预览共用一个属性。用 `Desktop::reactive` 创建窗口时只描述一次控件，框架会为每个控件记录它读到的状态。下例可直接使用本指南开头的依赖配置运行。

```rust
use zui::{desktop::Desktop, ui::LayoutExt, widgets::NumericRange};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    Desktop::reactive(|ui| {
        let enabled = ui.state(true);
        let volume = ui.state(50.0);
        let range = NumericRange::new(0.0, 100.0, 1.0).unwrap();
        let slider = ui.slider(range).bind(&volume).enabled(&enabled);
        let reset = ui.button("重置").enabled(&enabled);
        ui.connect(reset.clicked(), slider.set_to(50.0));

        ui.column([
            ui.checkbox("允许编辑").bind(&enabled).build(),
            slider.build(),
            ui.number_input(range).bind(&volume).enabled(&enabled).build(),
            ui.display(&volume, |v| format!("音量 {v:.0}%")),
            reset.build(),
        ]).gap(12.0)
    })
    .title("音量设置")
    .size(360.0, 260.0)
    .run()
}
```

- 单个控件可以直接写 `ui.switch().value(true).on_edit(|_, v| println!("{v}")).build()`。需要共享时用 `ui.state(initial)` 创建属性，再给每个控件调用 `.bind(&source)`。属性和表单字段都能作为数据源。最后一次调用 `value` 或 `bind` 决定值的来源。
- 在 `.build()` 前获取信号和槽。构建会消耗控件描述，返回统一的 `Region`，可在同一个数组中组合不同类型的控件。连接只创建一次，局部刷新复用已有路由。
- `ui.connect(signal, slot)` 按注册顺序调用各个槽。槽的参数为 `(&mut M, T)`，点击的载荷为 `()`。只处理一次点击可写 `.on_click(|model| ...)`。需要转换、筛选或转发时用 `signal.map(...)`、`signal.filter(...)` 或 `ui.emitter::<T>()` 配合 `emitter.forward()`。组件须持有发射器。
- 连接随发送端或注册它的作用域释放。可保存返回的 `Connection` 并调用 `disconnect()` 提前断开。忽略返回值会保留连接。控件槽通过弱引用访问目标，目标释放后调用无效。信号仅用于 UI 线程，后台操作走 `ui.tasks()`。
- `.enabled(&enabled)` 控制单个控件，`ui.enabled_by(&enabled)` 作用于组，复杂条件可用 `ui.disabled_when(move || …)`。只读预览用 `ui.display(&source, format)`，读取多个属性时用 `ui.text(move || …)`。
- 自定义视图用 `ui.view`，自定义编辑器用 `ui.custom(&source, build)`。闭包会在依赖变化时重新执行，捕获的数据需满足 `'static`。
- 已有 `Component` 可以在初始化时用 `ReactiveUi::new(scope, events, families)`，在 `view` 中挂载保存的区域。可参考[设置表单](../examples/widgets/src/pages/bindings.rs)。

### 动态组件、字段与操作

`use zui::prelude::*` 会导入 `LayoutExt` 和 `batch`。响应式布局统一写成 `ui.column(children).gap(12.0)` 或 `ui.row(children).align_center()`。还可以使用 `ui.grid(columns, children)`、`ui.stack(children)` 和 `ui.scroll(content)`。普通 `View` 和响应式 `Region` 共用尺寸、边距、伸缩和对齐方法。用 `.surface(|c| c.background(color).border(line).radius(8))` 一次创建带装饰的容器，再设置外层尺寸。

```rust,ignore
let expanded = ui.state(true);
let ids = ui.state(vec![10_u64, 20]);
let rows = ui.for_each(&ids, |id| *id, |ui, id| {
    ui.checkbox(format!("设备 {id}")).value(true).build()
});
ui.column([
    ui.checkbox("显示设备").bind(&expanded).build(),
    ui.when(&expanded, move |_| rows.clone()),
    ui.button("倒序").on_click(move |_| {
        let mut next = ids.get();
        next.reverse();
        ids.set(next).unwrap();
    }).build(),
]).gap(8.0)
```

- `ui.component(|ui| ...)` 为可复用组件创建作用域。子组件用 `ui.state` 持有私有值，接收父组件的字段或类型化回调协作。事件和任务结果跟随作用域释放。用 `ui.on_dispose(cleanup)` 注册一次性清理，父作用域销毁也会释放子作用域。清理可能发生在视图更新期间，请勿从清理回调写入属性。
- `ui.when` 在条件为真时构建子组件，变为假时卸载。若需要每次打开都重新初始化，请在闭包内创建字段和区域。上例把列表放在外层，折叠时仍保留行字段。
- `ui.for_each` 适合中小集合。业务键必须唯一，重排保留作用域，删除释放行，输入值改变时重新建立该行绑定。大集合使用下文的虚拟列表。
- `batch(|tx| { tx.set(&expanded, true); tx.set(&ids, vec![10, 20]); })` 支持属性和属性字段。暂存期间读取原值，提交前统一检查作用域，同一字段以最后一次写入为准。返回值是实际改变的字段数。普通 `set` 不参加暂存。
- 字符串可用 `text_area(lines)`，数值可用 `stepper(range)`，时间与颜色可用 `time_picker(time)` 和 `color_picker(color)`。响应式日期字段支持 `date_picker(date)`，单选 ID 支持 `combo_box(&items)`。弹层按激活时的按钮位置打开，Esc 或外部点击关闭。自行装配 `Component` 时用 `ui.root(content)` 挂载弹层，窗口和路由页面会自动挂载。
- `Vec<TableRow>` 字段用 `ui.table(&rows, columns).editable(column_id).validate(check).on_select(handler).build()` 创建表格。列宽、选择和字符串排序保留在组件内部，校验通过后根据行列 ID 写回源数据。需要自定义单元格或虚拟行时使用 `DataGridView`。

运行 `cargo run -p zui --example device-panel --locked` 查看[设备配置示例](../crates/zui/examples/device-panel.rs)，包括条件组件、编辑校验、批量复位和后台计算。

<a id="pages"></a>

### 多页面导航和状态共享

从仓库根目录运行 `cargo run -p zui --example pages --locked`。在[声音设置示例](../crates/zui/examples/pages.rs)里，首页和开关页共用同一个布尔属性。音量编辑页单独持有草稿，进入开关页再返回仍能继续编辑。保存时首页接收新值，取消时丢弃草稿。

使用枚举表达页面和参数，为它实现 `zui::navigation::Route`。关联类型 `State` 声明窗口共享的数据和服务，`Output` 声明返回类型。无返回值时使用 `()`，多种返回值可以用一个业务枚举区分。编译器检查路由分支、参数和返回类型。

```rust,ignore
Desktop::pages(Screen::Home, |scope| Audio {
    enabled: scope.property(true),
    volume: scope.property(50.),
}).run()
```

共享状态工厂每个窗口执行一次，框架把同一份状态注入各页的 `ui.shared()` 和事件里的 `nav.state()`。页面私有值用 `ui.state(initial)` 创建，跨页面字段用 `ui.slider(range).bind(&ui.shared().volume)` 连接，表单可以使用 `FormSession::new(ui.scope(), initial)`。重复打开同一路由也有独立的页面作用域。页面的 `build` 在创建实例时执行一次，动态显示请用 `ui.display`、`ui.text` 或 `ui.view` 读取属性。

| 调用 | 行为 |
| --- | --- |
| `ui.link("开关", Screen::Sound)` | 创建导航按钮，要求路由实现 Clone |
| `nav.push(route)` | 压入新页面，原页面进入历史 |
| `nav.open(route, callback)` | 压入页面并登记一次性返回处理，回调接收共享状态和可选结果 |
| `nav.finish(value)` / `nav.back()` | 分别返回 `Some(value)` / `None`，在根页调用无操作 |
| `nav.replace(route)` | 替换当前页，延续原调用方的返回通道 |
| `nav.reset(route)` | 清除全部页面与待返回回调，从新根页开始，保留窗口共享状态 |

```rust,ignore
ui.button("编辑").on_click(|nav| {
    let initial = nav.state().volume.get();
    nav.open(Screen::EditVolume(initial), |audio, result| {
        if let Some(volume) = result {
            audio.volume.set(volume).unwrap();
        }
    });
}).build()
```

返回回调在子页面销毁之后、父页面重新显示或重建之前执行。父页面使用 `Dispose` 时，回调应写入共享状态，原页面的局部属性已经失效。关闭窗口或重置整个栈时，调用方也会销毁，框架直接释放待返回回调。

#### 页面生命周期与缓存

在 `build` 中用 `ui.on_lifecycle(move |event| …)` 注册处理器。事件描述导航栈顶的变化，窗口遮挡与恢复不会切换页面。重写 `Route::cache` 可按页面选择策略。

| 策略 | 切换到子页面 | 返回 |
| --- | --- | --- |
| `PageCache::KeepAlive`（默认） | 保留页面状态和完整控件树，暂停输入、布局与绘制 | 恢复焦点、编辑草稿和滚动位置，按最新状态协调 |
| `PageCache::KeepState` | 保留页面属性、区域和订阅，释放控件树 | 原实例收到 Shown，重新创建控件 |
| `PageCache::Dispose` | 收到 Hidden、Disposed，释放作用域，仅保留路由参数与返回通道 | 创建新实例，收到 Created、Shown |

退出栈或替换时销毁页面实例。缓存按栈条目保存，反复 `push` 会增加历史深度，同层替换用 `replace`。`Desktop::pages(...).page_cache_limit(3)` 默认最多保留三个隐藏控件树，超限后优先释放离当前页最远的树，仍保留页面状态。设为 0 即只保留状态。可用 `nav.cached_trees()` 查询当前缓存的非活动控件树数。隐藏时结束指针捕获和平台输入法会话，返回时重新同步。必须跨淘汰保留的内容请放在页面属性或表单中。

`ui.tasks()` 的任务结果跟随页面作用域。保留页隐藏期间仍可处理后台结果，销毁后待处理结果会被丢弃，后续投递返回 `PostError::Disposed`。已经运行的工作线程不会被强制终止。

### 类型化控件

`ui.heading`、`ui.text` 和 `ui.button` 使用应用配置的主题与字体。已有控件可通过 `ui.control` 接入。通用入口会分配动作标识，`.on` 处理控件的类型化事件，`.on_value` 只处理 `ValueView` 的值变更。主题、样式和当前值仍通过原有控件配置传入。

```rust,ignore
ui.control(|action| SliderView::themed(&theme, range, settings.size, action))
    .on_value(Message::SetSize)
```

同一个控件描述用于列表时，用 `.keyed(item.id)` 同时指定视图和消息路由的稳定身份。对使用快捷入口或组合控件的列表，可用 `ui.scoped(item.id, |ui| ...)` 区分路由，并给列表项根视图设置同一个业务键。

组合控件可使用 `ui.route(build, map)`，由构建闭包把动作标识交给原有组件。若同一个标识承载多种事件，可用 `ui.route_actions(build, ActionRoutes::default().on(...).on(...))` 为各类型分别注册转换。现有 `ViewApplication` 可以按页面使用 `MessageRoutes`，在 `view_committed` 中提交对应的路由，在处理动作时通过 `resolve` 取得消息。数据页展示了表格、树、分栏和多行输入的接入方式。 [数据页源码](../examples/widgets/src/pages/data.rs)

### 控件联动与组件消息

消息视图用 `ui.binding(当前值, 修改消息)` 描述一次绑定。多个编辑器复用这个描述，只读预览通过 `level.value()` 读取字段。一次输入只产生一次业务修改请求。下面的滑块和数值输入框共享同一范围和更新逻辑。

```rust,ignore
let level = ui.binding(settings.level, Message::SetLevel);
column([
    ui.slider(&level, range),
    ui.number_input(&level, range),
    ui.text(format!("当前值 {}", level.value())),
]).build()
```

可复用的编辑器组只需接收 `&impl EditField<Value = T>`，调用方选择字段来源。响应式组件在创建阶段调用一次 `events.field(&property)` 或 `events.field(&form_field)`，在视图里同样调用 `editor`。字段从所属组件或表单读取最新值，按编辑器类型复用订阅。普通消息模型则由消息处理器决定是否接受修改。两种方式都复用控件的 `ValueView` 值提取规则，文本的提交或拒绝事件不会被当作新的字段值。构造可能失败的编辑器使用 `try_editor`，例如 Stepper 会返回范围校验错误。

消息视图直接用 `ui.button("加一", count.saturating_add(1))` 发送新值。需要接管窗口事件或离屏绘制时，可以用 `MessageApplication::new(...).on_window_event(...)` 装配同一套类型化消息路由。窗口回调负责处理关闭事件。

单选列表、分段选择器和页签可以共享一个 `u64` 字段和一组稳定的业务 ID。下例使用消息页面，切换任意控件都会发送同一种消息。

```rust,ignore
let choice = ui.binding(self.selection, Message::Select);
let items = [(10, "草稿"), (40, "已发布")];
column([
    ui.segmented(&choice, &items),
    ui.list(&choice, &items),
    ui.tabs(&choice, &items, |id| Some(zui::widgets::TabId(id)), |id| ui.text(format!("当前分类 {id}"))).unwrap(),
]).build()
```

响应式页面用 `ui.segmented(&items).bind(&choice).build()` 和 `ui.list(&items).bind(&choice).build()`。页签可用 `ui.tabs(&choice, [(10, "草稿", drafts), (40, "已发布", published)])` 传入各页的区域。ID 重复或初始选中值不存在时返回 `TabsError`。后续外部写入未知 ID 时，页签栏保留，内容区清空，用户可以重新选择。

当组合控件需要自定义事件转换时，`binding.route(build, requested)` 让每个控件声明如何展示字段、如何从自己的事件取值。字段统一决定发送哪条业务消息。

子页面使用自己的消息类型，例如 `Settings::view(&self, ui: &Ui<'_, SettingsMessage>)`。父页面在组合处写 `ui.map(Message::Settings, |ui| settings.view(ui))`。页面里的按钮、字段编辑和组合控件事件会通过这一个转换进入父页面。循环中重复挂载同一个子组件时，使用 `ui.scoped(item.id, ...)` 并为子视图设置对应的稳定 Key。

### 状态归属和访问权限

- 控件持有 hover、光标、选择区、IME 和临时编辑草稿等内部状态。
- 页面或组件作用域持有共享选择、设置草稿和筛选条件。
- 业务模型持有持久化数据、权限与领域规则，使用事件或后台完成回调提交结果。
- `Computed<T>` 表达纯派生值，如按钮可用性和显示文本，不执行文件保存、网络请求等操作。

`Scope::property` 返回可写 `Property<T>`；`read_only()` 返回没有写接口的 `Read<T>`。可用 `Scope::named_property` 给诊断命名，名称不参与身份和绑定。属性句柄的克隆共享同一个值，不复制业务状态。相等写入不产生变更。

作用域控制写权限，组件字段持有值句柄。作用域结束后属性仍能读取最后值，写入返回 `WriteError::Disposed`；作用域注册的事件和后台结果也失效。`ScopeToken` 是弱生命周期能力，不延长组件寿命。

状态归属独立于布局父子关系。移动、隐藏或重新挂载控件不会重建仍由页面持有的属性。若希望关闭子页面即清理状态，应让子页面持有自己的 `Scope`，而不是把所有状态留在应用根作用域。

### 直接连接控件

输入框持有自己的值。输入、清空和提交可分别连接到不同操作。可运行的[信号与槽示例](../examples/widgets/src/pages/signals.rs)还演示了过滤空白提交和在组件卸载时自动解绑。

```rust,ignore
let query = ui.text_input("搜索")
    .on_edit(|_, value| println!("编辑 {value}"))
    .on_submit(|_, text| println!("搜索 {text}"));
let count = ui.label("共 0 个字符");
let clear = ui.button("清空");
ui.connect(clear.clicked(), query.set_to(String::new()));
ui.connect(
    query.value_changed().map(|s| format!("共 {} 个字符", s.chars().count())),
    count.set_text(),
);
ui.column([query.build(), count.build(), clear.build()]).gap(8.0)
```

| 信号 | 快捷写法 | 触发条件 |
| --- | --- | --- |
| `value_edited()` | `on_edit` | 用户操作当前控件并成功改变值 |
| `value_changed()` | `on_change` | 属性或本地值发生变化，包含程序写入和其他控件的修改 |
| `submitted()` | `on_submit` | 单行文本输入框提交，内容相同也可再次提交 |

多个处理器按连接顺序执行。直接连接只传递后续事件，初始值由控件指定。值变化在 UI 分发边界处理，同一轮连续写入合并，回到原值时不通知。每个变化观察器一轮最多通知一次，防止循环回写。多个控件要始终一致时，给它们绑定同一个属性，避免两条方向相反的转换规则产生冲突。

公共契约 `ActionView` 描述主要动作类型，`ValueView` 描述可控值和哪些动作请求修改它。当前按钮、滑块、数值输入、复选框、开关、切换按钮、单选组与文本输入已接入相应契约。第三方控件也能自行实现这些契约，核心无需注册或识别其类型。实现了 `ValueView` 的第三方控件会自动接入字段接口。Stepper 通过 `FieldEditor` 保留构建错误，调用方用 `try_editor` 处理。弹层开启、提交、拒绝等业务动作可以通过类型化消息单独处理。

数值输入中的 `-` 等未完成/无效文本留在控件内部，只有合法提交改变属性。文本输入的 Changed 更新绑定，Submitted / Rejected 不被误当作新值。若提交需要触发业务操作，可注册类型化事件处理器并明确区分动作。

### 表单草稿与集中保存

需要在同一页面维护多个字段、校验并统一保存时，在组件创建阶段建立 `FormSession<T>`。组件持有草稿和最近一次确认的值，业务提供校验与持久化。每个字段创建一次 `session.field(...)`，同一字段的多个编辑器或预览复用这个句柄。

```rust,ignore
let form = FormSession::new(ui.scope(), settings);
let name = form.field(|data| &data.name, |data| &mut data.name);
let size = form.field(|data| &data.font_size, |data| &mut data.font_size);
let name_view = ui.text_input("名称").bind(&name.local()).build();
let size_view = ui.slider(range).bind(&size).build();
```

- 多个编辑器实时联动时用 `ui.text_input("名称").bind(&name)`。单个文本框只需在保存时读取草稿，可用 `ui.text_input("名称").bind(&name.local())`。每次输入都会写入表单，文本框无需逐字重建。取消编辑或调用 `reset` 切换记录时，框架会同步重置文本缓冲。
- 在保存事件中调用 `form.save(&tasks, |model| &model.form, validate, persist)`。校验在 UI 线程运行，持久化闭包在后台只读取提交快照。自行选择执行器时可以用 `begin` 和 `finish` 管理同一提交。任务与表单应关联同一组件作用域。
- `status().errors()` 可获取表单和字段错误。使用 `FormView::build_with_errors` 按字段 Key 显示错误。成功回执更新最近确认值，保留提交后继续修改的草稿；较旧草稿的失败回执不会覆盖当前错误。切换记录会使旧回执失效，已发出的持久化请求仍由业务按记录标识处理。
- `cancel` 恢复最近确认值。视图可以显式调用 `is_dirty` 来实时控制保存按钮，这会订阅整份草稿。只需提交时读取值的页面，可以让保存按钮保持可用并在提交时校验。默认文本框和原有 `Property` 绑定的行为保持一致。

### 派生状态和更新边界

`Read::map` 或 `Computed::new` 创建只读派生值。依赖由每次读取发现，支持条件分支；派生值当前按读取求值，不缓存计算结果。递归计算检测到环时给出诊断，避免无限递归。框架禁止派生计算和视图观察期间写入属性；用户闭包中的任意外部副作用仍需由调用方避免。

常规属性写入立即可读，重复写入合并刷新。需要先暂存多项写入再统一通知时用 `batch`。所有控件动作在输入传播结束后按顺序处理，业务事件不会合并。普通 Rust 字段不会自动被观察：可以继续返回 `ViewAction::rebuild()`，或把需要自动刷新的界面数据通过属性暴露。外部业务模型可以将快照写入属性，不需要把整个业务层改写为响应式对象。

### 组件区域和自动局部刷新

`Region::new` / `Region::named` 创建独立观察区域，捕获所需属性和事件句柄；在父组件中放置 `region.view()`。

- 单个区域变化、父视图自身没有变化时，框架定位区域并调用既有子树协调接口。
- 父区域变化覆盖子区域。多个独立区域同时变化时，框架先校验整批子树，再一起提交。根视图自身变化、显式请求整根更新或无法定位区域时，框架重新构建根视图。
- 业务不需要持有 NodeId 或选择更新节点。
- 已隐藏的区域不参与刷新；重新挂载时读取最新状态。

区域的根样式和 key 必须写在区域构建闭包内部，不能在 `region.view()` 返回后额外修改，否则下一次局部更新无法复现那些修改。同一区域实例只能挂载一次；嵌套区域应有不同的根节点。普通小页面不必拆分区域。

保留树维护 `ViewMarker` 到节点的索引，挂载和卸载同步更新。上层只对已入队的区域查询索引；标记不改变 Key 匹配、布局和控件行为。控件自身的瞬时状态仍遵循原有 Key 规则，跨父节点移动不保证保留光标等内部状态；页面属性不会因此丢失。

### 事件生命周期

`Events::on` 注册类型化处理器，框架在执行时提供短期的 `&mut Model`，不需要长期捕获业务对象的可变借用。保留返回的 `Event<T>`；最后一个克隆释放时自动解绑。`Events::scoped(&child_scope)` 将注册关联到子页面，作用域结束即释放处理器，即使外部还留有旧事件句柄。

`Events` 可克隆并用于动态创建子组件。事件 ID 在同一个应用内不复用，避免旧动作误命中新订阅。回调执行期间不持有注册表借用，因此处理器可以安全地创建或销毁子组件及其订阅。

### 后台结果与外部唤醒

面向按钮等重复操作，使用 `ui.tasks().command(work, finish)`。后台函数接收拥有所有权的输入并返回 `Result<T, E>`。完成回调在 UI 线程执行，可直接捕获字段。命令运行期间再次调用 `run` 返回 `Ok(false)`，可用 `is_running()` 驱动可用状态。线程创建失败由 `run` 返回，业务错误和工作线程 panic 分别传给 `CommandError::Failed` 和 `CommandError::Panicked`。作用域销毁或最后一个命令句柄释放后丢弃结果，已执行的外部操作不会自动撤销。

`ReactiveApplication::with_tasks` 在创建时额外提供 `Tasks<Model>`：

```rust,ignore
tasks.spawn(
    move || service.save(snapshot),
    |model, result| {
        model.apply_save_result(result);
        ViewAction::default()
    },
)?;
```

工作闭包只接收拥有所有权的数据快照。完成闭包在 UI 线程取得 `&mut Model`，可以写属性并触发正常刷新。`Tasks::spawn` 是阻塞任务的便捷入口；已有异步执行器可使用 `Tasks::sender()` 和 `TaskSender::post`，无需框架依赖特定执行器。

结果队列容量为 256，发送是非阻塞的，返回 Disposed / Full / Closed。成功发送后若作用域已结束，UI 仍会丢弃结果；销毁作用域不强制终止已经运行的工作线程。业务错误应作为 Result 值传回，任务 panic 由 JoinHandle 报告，应用按需要保留并检查句柄。这不是持久化消息队列。

桌面后端实现下层平台契约 `EventWaker`，将外部唤醒交给 `WindowEvent::ExternalWake`，独立于业务定时器和动画。平台不携带或解释任务结果。窗口未连接时结果可排队，重连会唤醒处理；不提供 EventWaker 的自定义平台须主动驱动事件来处理结果。单独在窗口循环之外调用 Property::set 不会唤醒平台，跨线程必须通过结果队列。

<a id="layout"></a>

## 布局与滚动

从 `zui::widgets` 导入容器，从 `zui::api::layout` 导入布局值。容器输出普通 `View`，动态子项必须使用稳定业务 Key；Key 只在同一父节点内维持身份。

| 入口 | 用途 |
| --- | --- |
| `Container::new(child)` / `empty()` | 单子项盒子或背景占位 |
| `row(children)` / `column(children)` | 横向/纵向 Flex；可配置伸缩和换行 |
| `grid(columns, children)` | Grid 自动放置与固定、百分比、auto、fr 轨道 |
| `stack(children)` | 同一内容区域叠放，后面的子项在前景 |
| `ScrollView::vertical` / `horizontal` / `both` | 有限视口中的普通滚动内容 |

```rust,ignore
use zui::api::layout::{Dimension, Edges};
use zui::widgets::{ScrollView, column};

let content = column(items)
    .padding(16.0)
    .gap(8.0)
    .build();
let list = ScrollView::vertical(content)
    .keyed("devices")
    .style(|s| {
        s.width = Dimension::Percent(1.0);
        s.height = Dimension::Length(240.0);
        s.padding = Edges::all(12.0);
    })
    .build();
```

### 尺寸和对齐

尺寸为逻辑单位、border-box。`Length` 固定尺寸；`Percent` 相对于包含块，不能在父尺寸不确定时按屏幕尺寸计算；`Auto` 由内容与布局规则决定。`grow` 分配剩余主轴空间，不保证等宽；`shrink` 控制收缩。固定视口中的弹性子项必要时设置 `min_width/min_height = Length(0.0)`，允许小于内容自然尺寸。

`MinContent/MaxContent` 可用于 width、height、basis，不能用于 min/max 尺寸。Flex 的 `align` 控制交叉轴、`justify` 控制主轴；Stack 的 `align` 控制垂直、`justify_items` 控制水平，子项通过 `align_self/justify_self` 覆盖。Stack 自动尺寸取子层最大贡献，不累加高度；不接受非零 gap、wrap 或显式轨道。

容器可以直接链式设置 `width`、`height`、`padding`、`gap`、`align`、`justify` 和 `wrap`。例如，`row(items).gap_xy(24.0, 12.0).wrap(true)` 分别设置横向间距和行间距。`gap` 同时设置两个方向。构造器管理布局 kind，`.style(...)` 可继续设置逐边内边距、Grid 轨道及其他高级属性。链式方法和 `.style(...)` 按调用顺序修改同一份配置。

`background/radius/border` 配置容器表面；圆角不会自动裁剪子内容。`clipped(true)` 约束绘制和命中。普通容器表面不命中，透明颜色也不会让其他可命中的控件自动穿透。Stack 本身不提供模态、Portal 或弹层关闭行为。

### 滚动与滚动条

滚动轴必须有有限视口约束；完全自动尺寸会随内容增长，不一定产生滚动范围。纵向内容按视口宽度换行，横向/双向可采用自然宽度。普通滚动只改变偏移和绘制，内容/视口变化后夹取到有效范围。

滚轮、方向键、PageUp/PageDown、Home/End、轨道翻页和滑块拖动共享滚动状态。实际移动时消费滚动；边界未移动时可冒泡到外层，不分配同一事件的剩余位移。`scrollbar(None)` 隐藏滚动条但保留其他滚动方式；覆盖式滚动条不占布局空间，应给内容留出适当内边距。滑块使用细圆角外观，输入命中与绘制几何保持一致。

<a id="virtual-list"></a>

## 虚拟列表

普通 ListBox/ScrollView 仍持有全部内容。大量行使用 `VirtualListView`，只创建可见项和预加载项；行工厂必须可重复调用、无 I/O 副作用，并返回有稳定业务 Key 的 View，或通过 `row_keys` 统一指定。

| 模式 | 适用情况 | 更新规则 |
| --- | --- | --- |
| `new(count, row_height, factory)` | 统一行高 | 固定索引不分配逐行尺寸数组 |
| `variable(Rc<[f64]>, factory)` | 已知逐行高度 | 普通重建 clone 原 Rc；新数组触发 O(N) 索引重建 |
| `measured(count, estimate, data_revision, factory)` | 高度由内容决定 | 未测量行使用估值，可见行由实际布局修正 |

`overscan` 是每侧额外行数，默认 2；`max_realized` 默认 512，超限在调用工厂前拒绝。`index_limits` 控制索引资源，不能代替树节点、文本及应用数据预算。零视口不创建行。

自动模式在宽度、字体 epoch、count、估值、gap 或 `data_revision` 变化时重建高度缓存。内容、字号、行样式、排序或业务身份变化时，应用须增加 `data_revision`。估值应接近实际高度，避免触发行数预算或布局收敛上限。

`preserve_visible_anchor` 保持首个可见逻辑索引及项内偏移，自动模式默认开启。排序、过滤和插入删除时可提供 `row_keys(Rc<[Key]>)`，框架将按首个可见业务键重新定位，并保留项内偏移。键数量必须匹配行数且唯一，顺序不变时复用同一份 Rc。显式滚动指令优先。测量索引达到预算时丢弃远端测量，重放当前窗口一次，窗口本身超限仍会返回错误。

`scroll_to(offset, revision)` 与 `scroll_to_index(index, alignment, revision)` 支持像素/索引跳转；相同请求不会在普通重建时反复拉回位置。对齐支持 Start、Center、End、Nearest。跳转与获取焦点是两个步骤，先完成布局，再按业务 Key 查找新节点，不能保存旧 NodeId。

`on_navigate(ActionId)` 可生成 `VirtualListNavigate`，由应用完成“确认目标业务行 → 更新索引定位 → 布局后在 `take_focus_request` 选择首/末可聚焦后代”。未启用时仅遍历已挂载树；`navigable_rows(Rc<[usize]>)` 声明可聚焦行，索引须严格递增、无重复且在范围内；重排或禁用状态变化时同步更新。虚拟 DataGrid 不会自动装配这条跨行链路。

离屏行回收会清理焦点、捕获和组合输入；业务值放模型，编辑草稿使用 [TextInputDraft](#text-input)。`compact_index(max_scratch_bytes)` 显式压缩恢复默认估值的索引路径，不淘汰仍有效的测量；在维护时调用并触发布局，不能每次滚动都压缩。

<a id="controls"></a>

## 控件选择与交互

除文本编辑器外，受控控件通常只报告操作意图：应用接受后更新模型，再重建描述；不回写则显示原值。动作绑定或禁用状态变化应取消未完成手势。常用构造入口是 `XxxView::themed`，具体事件、错误及样式字段查对应 rustdoc。

### 基础控件

| 控件 | 关键行为 |
| --- | --- |
| Button / ToggleButton | Button 发出激活；Toggle 发出切换请求。鼠标在原目标内释放激活，Space 松开激活，Enter 首次按下激活；Escape/失焦取消 |
| CheckBox | 受控勾选及混合态；应用解释业务含义 |
| RadioGroup | 稳定选项 ID、受控单选；禁用项跳过 |
| Switch | 受控布尔值，动画不改变业务确认规则 |
| SegmentedControl | 单选分段组；零间距共享外框，活动项承载键盘导航 |
| Slider | 水平有限数值范围；拖动连续提出值，应用回写；范围/绑定变化取消旧手势 |
| NumberInput | 非法数字草稿留在控件；Enter 校验，Escape/失焦恢复确认值；Up/Down 请求步进 |
| Stepper | 组合增减按钮与范围检查，构建错误须显式处理 |
| Progress | 确定进度与不确定动画；不确定动画按宿主时间调度 |

禁用通常阻止交互，不代表透明穿透。数值必须有限并满足各控件范围约束；不要把控件校验当作业务权限校验。

### 列表、页签与折叠

| 控件 | 状态与生命周期 |
| --- | --- |
| ListBox | `selected` 单选；`multi_selection` 受控多选；`activation_only` 只在确认时提交，与多选互斥 |
| Tabs | 稳定 TabId，仅挂载选中页；重排保留同页身份，切页卸载旧页 |
| Disclosure | `expanded` 由应用确认，收起卸载内容；disabled 只禁止标题，不禁用内容 |
| Accordion | Single/Multiple 展开策略，均允许全收起；稳定 AccordionId，重排保留仍挂载内容 |

ListBox 占一个 Tab 停靠点，方向键、分页和字符前缀定位移动活动项。字符搜索按单次事件进行 Unicode 小写前缀匹配，不做拼音、累积搜索或 IME 搜索。多选支持 Ctrl/Command 切换、Shift 范围、Ctrl/Command+A；过滤或折叠隐藏的已选数据由应用维护。所有行和排版驻留，海量数据应使用虚拟列表。

Tabs 默认紧凑横向布局，`compact=false` 等宽。`closable` 显示关闭按钮并支持 Ctrl/Command+W；`reorderable` 启用同栏拖动排序及 Ctrl/Command+Shift+左右键。应用处理 `TabCloseRequested/TabReorderRequested` 后更新顺序和选择。`detachable` 仅产生拖出请求，不创建独立窗口。关闭当前页需选择有效替代项或 None；持久页面数据和草稿由应用保存。

Accordion 标题支持上下/Home/End 导航，导航只移动焦点，Space/Enter 切换展开；内容中的按键不参与标题导航。所有标题仍构建，适合有限数量的设置分组。

### 树、表格与表单

| 控件 | 用法与限制 |
| --- | --- |
| TreeView | 应用持有 expanded/selected；支持加载状态、多选、普通树移动请求和固定行高虚拟树 |
| TableView | 只读文本表格、行选择与排序请求；排序由应用执行 |
| DataGridView | 文本编辑、校验、列宽请求、固定表头、虚拟行及自定义单元格 |
| SplitterView / SplitPaneView | 同一实现的两个名称；两栏比例、拖动和键盘调整，不是停靠系统 |
| Form/FormField | 标签、帮助、必填标记及错误展示；应用负责校验与提交 |
| GroupBox / Separator | 分组边框、横向或纵向分隔线 |
| Toolbar / StatusBar | 组合任意 View，不注册系统菜单或全局快捷键 |

TreeView 的 Unloaded/Failed 分支展开时发出加载请求，应用应先置 Loading 再异步回写。普通树拖放语义是“移入目标节点”，应用负责权限和结构更新；虚拟树不支持拖放组合。`build_virtual` 仅减少可见节点，仍保留完整输入及展平数据。

DataGrid 默认文本编辑器在 Enter 发出 `CellEdited`，失焦不自动提交；应用回写 rows 或设置 cell_errors。`cell_factory` 可返回任意 View，自定义编辑器自行发出应用事件。`drafts` 按 CellAddress 保存稳定 TextInputDraft；`virtual_rows` 的 revision 在内容、顺序、字体或错误提示变化时递增。表头与正文共享横向滚动，冻结列、范围选择等见路线图。

### 下拉、菜单与弹层

Select 是非编辑选择，ComboBox 是独立可编辑控件。ComboBox 的 query、selection 和打开状态由应用控制；支持子串搜索、`allow_custom` 自由文本及多选，过滤不删除隐藏选项的选择。Tab 从输入框进入候选列表，全选只作用于匹配项；远程搜索由应用提供结果。

Popup 挂载在视口大小的覆盖层 Stack 中，Anchor 使用该覆盖层的局部逻辑坐标。通过 `map_action_with_tree` 和 `Tree::presented_bounds(source)` 获取已提交的场景边界，再换算到覆盖层。滚动、布局或窗口变化后应用须更新锚点；示例会在尺寸/DPI 变化时关闭并在重开时重取边界。

交互 Popup 建立焦点作用域：Tab 不越界，外部指针点击被消费，移除后恢复仍可用的旧焦点。Escape/外部点击发送关闭请求；`close_on_outside=false` 只禁用外部点击关闭。被动 Popup 不占焦点，内容应为非交互控件。

Dialog/MessageBox 在同一窗口内复用 Popup。`show_title` 与 `show_close_button` 独立配置；关闭按钮发送关闭请求而非确认结果。正文滚动，标题和操作区固定；隐藏按钮不等于禁止 Escape 取消。Tooltip 默认延迟显示，不命中也不占焦点。

Menu/MenuBar/ContextMenu 由应用维护 open_path 并执行命令。菜单快捷键需应用主动解析；分隔项、禁用项不激活。`MenuBehavior` 默认悬停延迟 180ms、朝向子菜单容错 350ms、键盘后指针抖动阈值 4 逻辑像素；点击/键盘立即打开。共享焦点作用域及有期限的悬停切换不等于原生系统菜单。

### 日期、文件、颜色与通知

| 控件 | 应用责任 |
| --- | --- |
| Calendar / DatePicker / DateRangePicker | 提供月份、日期及范围；Date 为 1–9999 公历年，不含时区或系统当前日期 |
| TimePicker | 严格 HH:MM:SS，Enter 确认，非法输入保留草稿；不含时区或闰秒 |
| FilePicker | 提供目录与条目，处理打开/保存/进入目录请求；控件不读写磁盘，不是原生文件对话框 |
| ColorPicker | RGBA8、十六进制、HSV 平面/色相条；不是系统屏幕取色器 |
| Notification / Toast | 应用拥有通知队列；Toast 默认 3 秒自动隐藏，id/revision 不变不会重启计时 |
| Breadcrumb / Pagination | 应用处理导航和查询；分页从 1 开始，页码窗口有界 |

HSV 与 RGBA 事件可同时出现，避免重复业务副作用；保存 `HsvChanged.hsv` 可在饱和度/亮度为零时保留色相。文件扩展名过滤和名称检查不能替代路径规范化、权限检查及覆盖确认。

<a id="text-input"></a>

## 纯文本与编辑草稿

TextView 展示文字，字体由文字服务解析；TextInputView 用于单行，TextAreaView 复用同一编辑引擎并允许多行。单行拒绝换行、Tab 和控制字符，不自动删去粘贴中的非法字符。TextArea 的 Enter 插入换行，Tab 保留焦点遍历；超大文档分块能力见路线图。

### 本地编辑与外部回写

TextInput 先提交本地编辑，再发送 `Changed(String)`；它不是可通过“不回写模型”拒绝的请求。

| 外部更新 | 编辑状态 |
| --- | --- |
| text 与上次描述相同 | 保留本地草稿、选区和历史 |
| text 改成当前本地文本 | 视为确认，保留历史 |
| text 改成其他内容 | 替换缓冲，光标置末尾并清空历史 |
| revision 或编辑预算改变 | 强制开始新编辑状态 |

`Submitted` 表示单行 Enter 提交，`Rejected` 报告过滤、预算或几何错误。`read_only` 保留选择和复制，`disabled` 禁止聚焦编辑。placeholder 不进入文本值；invalid 只标记校验态；password 按字素掩码并禁止复制/剪切，但模型、历史与内存仍保留原文。

导航/删除遵循 Unicode 字素；Shift 扩展选择，Ctrl/Super 支持全选、剪贴板和撤销。词级操作使用统一 Control 绑定，尚未实现平台化快捷键。双向文字的光标位置与 affinity 由布局快照提供，不能只按字节加减实现视觉移动。

### 草稿回收和内存

应用按业务记录及字段保存 `TextInputDraft`，通过 `with_draft` 绑定。卸载移交已提交文本、选区、历史和滚动；重新挂载按相同外部同步协议恢复。每个句柄只允许一个活动编辑器，重复绑定返回 DraftInUse。

草稿不保留焦点、捕获、拖选、IME 预编辑或排版缓存。`clear` 丢弃空闲内容；`release_history` 仅释放空闲撤销/重做，保留文本和选择。活动状态应通过控件读取编辑内存，不能把草稿返回 DraftInUse 当作零占用。

`TextInputDraftCache<K>` 提供有界登记和显式维护。满额新 Key 返回 EntryLimit，不自动驱逐；`maintain(bytes, HistoryOnly)` 先清理最久未访问的空闲历史，可能无法达标。只有显式选择 DiscardIdleDrafts 才继续丢弃文本/选区，可能丢失未同步到业务模型的编辑。维护不释放登记名额；`remove` 仅移除空闲项。

这些预算仅覆盖所声明载荷，活动编辑器、Key、分配器、模型副本、文字及渲染缓存另计。维护应由应用在明确时机执行，不放在每帧绘制或行工厂内。

### 输入法与剪贴板

预编辑是独立显示快照，不修改已提交值或历史；Commit 作为一次撤销单元。失焦、禁用、只读或外部替换会结束旧会话。候选位置随实际布局、滚动及 DPI 桥接更新；真实平台验收状态见[路线图](roadmap.md#acceptance)。

启用 `zui/clipboard` 后 Desktop 注入原生纯文本剪贴板；自定义宿主可用 `with_clipboard`。未配置返回 Unavailable。剪切先复制成功再删除；粘贴先完整校验再一次性替换；失败不改变编辑状态。Wayland 支持还取决于合成器。默认 OS 适配不提供富文本 HTML/MIME。

<a id="rich-text"></a>

## 富文本编辑

富文本数据和事务契约位于 `zui_core::api::text`，排版由 `zui_desktop::text` 实现，编辑会话和控件由 `zui-widgets` 提供。应用通过 `zui::api::text` 和 `zui::widgets` 使用这些契约和控件，默认排版由 Desktop 装配。Markdown 解析、隐藏语法标记、源码映射和导入导出策略属于应用。

`RichText` 是不可变交换快照，应用仍可持有 rope、AST 等自身模型。样式区间使用 UTF-8 字节范围并校验字符边界，导航和删除遵守扩展字素边界；选区位置携带 affinity。`SpanStyle` 支持字重、斜体、字号、字体、前景/背景色、下划线和删除线。样式片段参与同一段落整形、换行和基线计算；绘制、命中、光标、选区和 IME 查询共享最终布局。不支持富文本的 TextService 明确报错，不静默退化。

纯文本 `TextInput` 的 revision 重置协议保持原有语义；富文本使用下面的版本确认协议，两者不能混用。

### 数据与编辑会话

- `zui_core::api::text::{RichText, SpanStyle, RichEdit, RichSelection, PositionMap}`：不可变快照校验、顺序非重叠样式区间、原子替换与完整样式覆盖。样式空隙继承基础样式。格式事务的位置映射为恒等映射。
- `TextService::layout_rich`：富文本能力为显式扩展；Parley 实现统一整形后导出字形颜色、背景和装饰线，并保留同一布局的几何。
- `zui_widgets::rich_edit::RichEditor`：公开编辑会话；`transact` 原子提交多操作，每步范围相对于上一步结果，返回顺序位置映射。`insert`、`paste`、`format`、`delete` 和 `undo/redo` 共用事务路径。
- `EditRequest` 包含 base_version/version、操作、位置映射、选区与结果快照。应用按请求顺序更新自己的模型，再 `acknowledge(version, snapshot)`；可以合并确认到较新请求，但不能把修改后的快照冒充确认。需要拒绝/变换编辑时，明确 `replace_external` 开始新会话。目前未实现跨外部替换保留历史的重基协议。
- 预编辑只改变 `display_document/display_selection`，不改变已提交文档与历史；确认旧请求不会清除较新本地内容或预编辑。`commit_preedit` 是单独撤销单位，失败保留预编辑。正常格式、导航及文档事务在组合期间返回 Composing，不会暗中中断输入法。
- 自定义控件可直接使用 `navigate`、`selection_at`、`set_selection`、`delete_range`、`transact` 修正显示位置或变换操作，无需访问 TextInput 私有实现。Markdown 源码映射仍由应用实现。
- 历史当前保留有界快照，待确认队列也受数量和负载上限约束；达到上限返回 BudgetExceeded 并保持原状态。布局缓存和可见区域处理见下文；有界快照历史不等于 rope 存储，超大文档应用仍可自管存储。

### 富文本控件接入

`RichTextInputView` 已接入公共 RichEditor，普通输入框保留原行为。应用收到 `RichTextInputEvent::Edit` 后回写 `document` 和 `version`；只有切换文档或明确拒绝/替换时才改变 `session`。`State` 事件可同步工具栏的选区、当前样式、组合状态、版本与撤销能力；错误通过 `Rejected` 和控件的 `sync_error` 查询暴露。

控件提供拖动/Shift 选择、方向键/单词/行导航、Ctrl/Cmd+A/C/X/V/Z、粗体/斜体命令、滚动和预编辑。测量与最终 prepare 使用相同文字服务；绘制、命中、选区与候选位置查询同一份准备结果。候选区域固定在视口有效边界内，滚动使光标暂时离开视口也不会把 IME 目标变成空值。样式背景先绘制，选区再覆盖其上，最后绘制字形和装饰。

### 扩展剪贴板

`Clipboard::read_format/write_formats` 支持 MIME 数据交换，默认实现保留 UTF-8 纯文本。`RichClipboardCodec` 由应用实现格式优先级、导入和导出，`RichTextInputView::clipboard_codec` 接入 Ctrl/Cmd+C/X/V。复制总是附带纯文本备选，粘贴检查负载预算后作为一个撤销单元；剪切必须复制成功才删除。桌面默认剪贴板适配仍只接受纯文本；需要原生 HTML/MIME 时应用注入支持这些格式的 Clipboard 服务，

### 段落样式与排版复用

`RichText::with_paragraphs` 接受每个 LF 段落的 `ParagraphStyle`（含末尾空段）；支持对齐、行高、段前后间距、首行/悬挂缩进。`RichEdit::Paragraph` 修改选区涉及的整段并返回覆盖段落的变更范围；位置映射保持恒等。插入换行继承所在段落的样式，删除分隔符后保留前段样式；完整文档替换使用传入文档属性，保证撤销请求在应用重放后与会话快照相同。

排版和缓存机制见[文字服务](internals.md#text)；CRLF 不暴露中间光标，末尾换行保留可编辑空段。

`layout_rich` 返回全文最终布局；长文档编辑使用下文的 RichViewport，仅布局可见区域。

### 原子行内图片

`InlineObject` 包含 UTF-8 字节位置、共享 ImageResource、逻辑尺寸和距顶部的基线。`RichText::with_objects` 要求位置递增、唯一且指向独立的 U+FFFC 字素，校验尺寸和基线；U+FFFC 占三字节，前后是唯一可编辑边界。未关联对象的 U+FFFC 仍作为普通文字处理。图片资源共享所有权，编辑预算计入对象元数据，图像像素预算由图像/绘制服务管理。

图片与字形共享布局和几何，选区包含对象矩形，标准控件在选中图片上绘制边框。

替换、切片、复制、粘贴、删除和历史均携带对象元数据并更新字节位置。图片为单一字素，因此 Backspace/Delete 不会拆分；不接受把组合附加符连接到占位符而破坏其原子边界的快照，失败保持原状态。Markdown 图片语法与图片文件加载仍由应用负责。

### 可见段落布局与滚动锚点

`zui_widgets::rich_viewport::RichViewport` 通过公共 `TextService` 实现可复用的可见区域布局，已接入 `RichTextInput`。它保留段落高度索引，仅准备可见段落、预取邻段以及选区端点邻段；离屏段落的字形和几何释放，高度在首次测量前为估值。返回快照仅包含已准备段落，离屏位置的光标查询返回 `UnpreparedPosition`。全文 `layout_rich` 仍可供导出或短文本调用。

内容变化保留相同前后段的布局，宽度/字体变化使段落布局失效。重排以视口顶部的文本位置和行内偏移恢复滚动；前方编辑先映射文本锚点，再更新高度索引。CRLF 在局部排版中去除分隔回车，同时保留全文位置。滚动触发布局准备，候选区域与绘制继续引用同一结果。

### 应用独立源码模型示例

`examples/rich-editor` 是独立 workspace 应用，使用标准 `RichTextInputView`，未复制 TextInput 内部逻辑。应用侧 `MarkdownModel` 保存源码、显示快照、版本及带 affinity 的 UTF-8 源码映射；逐条重放 `EditRequest.edits` 并与请求快照核对后正常确认，不通过修改 session 来回写。

编辑区支持富文本输入，下面展示应用生成的源码及选区位置。解析/序列化明确限定为非嵌套粗体、斜体和行内代码的示范，非 CommonMark 实现；不支持的组合属性仍保存在 rich snapshot，具体限制见[示例 README](../examples/rich-editor/README.md)。生产项目应使用自身 AST 和保真序列化策略。

<a id="appearance"></a>

## 主题与图标

主题提供语义配色、字号、间距和 `ControlMetrics`；字体族由应用提供。`themed` 在构建描述时解析主题，修改主题后需重建描述；仅改颜色通常只重绘，字号或尺寸变化需布局。主题不扫描字体或跟随系统设置。

统一交互配色优先级是禁用 > 按下 > 悬停 > 正常，选中态在该配色内独立处理。键盘焦点提示独立于填充，鼠标获得焦点不额外显示普通控件焦点环；输入框优先显示校验错误边框，其次显示实际编辑焦点。

`Icon` 使用共享的 24×24 单色矢量路径；`Icon::custom(path, stroke_width)` 支持填充或描边。Button/ListItem 有独立图标槽位；图标尺寸和颜色由控件样式决定。不依赖图标字体，不包含 SVG 解析或多色图标。

<a id="graphics"></a>

## 图片与自定义绘制

### Image 与 PNG

`ImageView::new(resource)` 默认 Contain、居中、Bilinear；其他 fit 模式为 Cover、Fill、None。资源像素尺寸作为固有逻辑尺寸，DPI 由渲染帧统一处理。显式布局尺寸、padding 和首选宽高比控制盒子；纯像素替换与尺寸变化应分别触发绘制/布局。

启用 `zui/image` 后使用 `zui::image::decode_png(bytes, DecodeLimits)`；文件和网络读取由应用负责。解码限制必须在创建资源前执行，`ImageLimits` 本身不能限制此前的解码分配。像素格式及资源身份见[内部机制](internals.md#resources)。

需要后台解码时显式依赖 `zui-image` 并启用 `worker`，使用 PngDecodeWorker 的 `try_submit/try_receive`。容量包含排队、执行中和未取回结果；满载立即返回 Full。按请求 ID 丢弃过期结果，仍须取回以释放名额。worker 不唤醒窗口，应用安排有限轮询或通知；Drop 不等待当前解码结束。容量不等于总内存预算。

### Canvas 与自定义 Widget

CanvasView 接收自然尺寸及 `(context, painter)` 回调，适合被动网格、刻度和装饰。坐标为节点局部坐标，使用 `content_bounds` 扣除 padding；默认裁剪内容，零尺寸不调用回调。Canvas 不命中、不聚焦；绘制回调不得执行 I/O 或修改业务状态。

绘制可使用公共路径、图片和已排版字形。需要输入、动画或生命周期时实现 ViewSpec/Widget，参考[自定义控件示例](../examples/custom-widget)。内部协议见[运行时](internals.md#runtime)。

<a id="paint-styles"></a>

### 绘制样式与图层

`Painter` 的 `fill`、`fill_rect` 和 `stroke` 都接受纯色或渐变画刷。以下示例在一个图层里绘制渐变扇形与虚线圆弧，再对整个图层施加阴影和透明度。

```rust
use std::f64::consts::PI;
use zui::paint::{Brush, DashPattern, Filter, Layer, LineCap, Painter, Path, StrokeStyle};
use zui::render::RenderError;
use zui::types::{Color, Point};

fn gauge(p: &mut Painter<'_>) -> Result<(), RenderError> {
    let center = Point::new(60.0, 60.0);
    let sector = Path::sector(center, 40.0, PI, PI)?;
    let arc = Path::arc(center, 46.0, PI, PI)?;
    let brush = Brush::Linear {
        start: Point::new(20.0, 60.0),
        end: Point::new(100.0, 60.0),
        stops: [(0.0, Color::rgb(12, 100, 220)), (1.0, Color::rgb(32, 220, 188))].into(),
    };
    let style = StrokeStyle {
        cap: LineCap::Round,
        dash: Some(DashPattern { intervals: [4.0, 4.0].into(), offset: 0.0 }),
        ..StrokeStyle::new(2.0)
    };
    let layer = Layer {
        opacity: 0.9,
        filter: Filter::DropShadow {
            dx: 0.0, dy: 3.0, sigma: 2.0, color: Color::rgba(0, 0, 0, 96),
        },
        ..Layer::default()
    };
    p.with_layer(layer, |p| {
        p.fill(sector, brush);
        p.stroke(arc, Color::WHITE, style);
    });
    Ok(())
}
```

| 能力 | 用法与约束 |
| --- | --- |
| 圆弧与扇形 | `Path::arc` 和 `Path::sector` 接收圆心、半径、起始角和扫过角。单位为弧度，零度向右，正方向顺时针，扫过角绝对值最多一圈。 |
| 渐变 | `Brush::Linear` 使用起点与终点，`Brush::Radial` 使用圆心与正半径。提供 2 到 256 个色标，位置在 0 到 1 之间严格递增。 |
| 填充 | 默认使用非零绕数规则。复合路径可用 `fill_with_rule(path, brush, FillRule::EvenOdd)` 按奇偶规则挖孔。 |
| 描边 | 可直接传线宽，或传 `StrokeStyle`。线帽支持 Butt、Round、Square，连接支持 Miter、Round、Bevel。虚线间隔为正数，按实线和空白成对给出，最多 256 项。 |
| 图层 | `with_layer` 对组内重叠内容只应用一次整体透明度。混合模式有 Normal、Multiply、Screen、Overlay、Darken、Lighten、Difference。 |
| 滤镜 | 选择 `Filter::DropShadow` 或 `Filter::GaussianBlur { sigma }`。模糊作用于图层内容，`sigma` 为逻辑单位下的标准差。非等比缩放时，模糊保持圆形，半径按两个主轴缩放系数的平均值调整。阴影偏移随图层缩放和旋转。需要组合滤镜时可嵌套图层。 |

图层可能需要临时表面。Vello 的保留模式按图层计算局部重绘区域，Skia 始终整帧重绘。可运行[窗口检查工具](../tools/README.md#窗口检查与控件演示)查看渐变、虚线、阴影和模糊。

<a id="opengl"></a>

### OpenGlView

通过 `zui-opengl` 嵌入局部 GL 内容，窗口可使用任意已启用的[绘制引擎](#renderers)。仅使用 `skia-opengl` 绘制整窗时无需此控件库。Windows/macOS 创建独立上下文和 FBO，再同步回读为 ImageResource；CPU/GPU 渲染器都可显示，但 GPU 路径需要重新上传，不是零拷贝。

在初次显示和 ScaleChanged 时同步 `scale_factor` 并重建。`request_redraw()` 更新 revision，仍需应用触发重建；`frame_interval` 请求连续帧，不保证目标 FPS。`visible=false` 暂停绘制/输入；父级裁剪不会自动设置该标志。

GL 回调固定在宿主线程，macOS 必须主线程。initialize/resize/render/destroy 中上下文可用，input 只改 CPU 状态；不要切换上下文、删除框架 FBO 或跨线程使用对象。destroy 必须容忍部分初始化失败。错误释放会话并显示 fallback_color，修改 revision 才重试。

默认 Opaque 强制 alpha=255；Straight 转预乘，Premultiplied 要求 RGB≤alpha。图像回读自动翻转行序，业务输出 sRGB 编码字节并自行设置混合/深度等 GL 状态。单采样目标；业务 MSAA 需 resolve 到框架 FBO。自管 Tree 时顺序为 layout → advance_animations → scene。

<a id="extras"></a>

## 图表与大屏

`charts` 启用 `zui::extras::charts`，`dashboard` 同时启用 charts 和大屏组合。采样、网络、格式化与刷新频率归应用，扩展组件不自行建立线程或持续帧循环。

| 组件 | 数据与行为 |
| --- | --- |
| Sparkline | 等间隔不可变样本，None 保留槽位并断线；最多 65,536 槽位，超量由应用显式降采样 |
| SparklineHistory | 固定容量环形历史；满额淘汰最旧槽位，snapshot 供界面读取，旧快照仍有效 |
| MetricCard | 标题、数值、单位、变化说明均为应用格式化字符串，可组合趋势图；不计算同比环比 |
| DashboardPanel | 切角装饰面板与内容布局；装饰不等同于多边形内容裁剪 |

Sparkline 的 range=None 使用有效样本极值；常量序列居中，空数据不绘制。指定范围须有限且递增，超界值饱和到边界；面积填充到底部，不是数值零线。绘图每次按样本全量构造路径；环形历史有界不代表快照、缓存和整个进程内存有界。

MetricTone 表达业务语义，应用决定涨跌是否有利；建议同时展示文字，不只靠颜色。完整多系列图表、坐标轴和大屏效果体系属于路线图。

<a id="host"></a>

## 宿主、焦点与窗口

| 场景 | 调用入口 |
| --- | --- |
| 普通桌面应用 | 使用 `Desktop::application` 装配状态、更新函数和视图。已有 `ViewApplication` 时使用 `desktop.run(config, &renderer, model)`。 |
| 离屏快照 | 使用 `Desktop::host` 构建宿主，再调用 `Application::draw` 生成场景。`WidgetHost::draw` 不推进控件定时。 |
| 自定义窗口驱动 | 用 `Application::update` 递送窗口事件，重绘时调用 `draw_frame`，传入同一目标上次成功呈现的连续帧（首次、重试、遮挡或不支持局部更新时传 `None`），将返回的 `FrameDamage` 随场景交给呈现器。控件期限到达时调用 `animate_action`。应用这些方法返回的 `WindowAction`，包括重绘、退出和业务唤醒请求。 |
| 替换布局或文字服务 | 开启 `zui-desktop` 的 `runtime` 特性，用 `WidgetHost::new(model, layout, text, limits)` 注入服务。 |

`animate` 保留给只返回重绘标志的调用方或自定义实现。驱动使用 `animate_action`，以保留同次推进产生的退出和唤醒请求。`ViewApplication::view` 描述 UI，`map_action` 和 `message` 处理业务动作，`update` 接收窗口事件及未消费的输入。

改变描述后返回 `ViewAction::rebuild()`，退出返回 exit，定时工作设置 window.wake_at。仅请求窗口重绘不会自动重建 View。不要将 NodeId 存为长期业务身份。

`take_focus_request(&ViewContext)` 在重建和布局成功后消费一次性焦点意图，返回 Focus 或 Clear。None 保持原焦点。先按业务 Key 查找当前且可用的后代。焦点请求可自动滚入，滚入失败时保留已变化的焦点。

WindowConfig 的 decorations、close/minimize/maximize_button 和 resizable 是原生能力请求，平台显示可能不同。隐藏关闭按钮不能阻止系统退出请求。自绘标题栏通过 NativeWindow 的 drag_window/set_minimized/set_maximized 操作；拖动须由鼠标按下触发，不支持的后端明确返回错误。

<a id="examples"></a>

## 运行与验证入口

在仓库根目录运行；外部业务项目应使用自己的包名。完整参数见各示例 README。

```sh
cargo run -p minimal --no-default-features --features cpu
cargo run -p widgets -- cpu --page bindings
cargo run -p widgets -- cpu
cargo run -p rich-editor -- cpu
cargo doc -p zui --no-deps --open
```

| 想查看 | 入口 |
| --- | --- |
| 单依赖接入 | [minimal](../examples/minimal/README.md) |
| 状态绑定、后台任务 | [widgets：状态与绑定](../examples/widgets/README.md#状态与绑定) |
| 传统控件与交互 | [widgets](../examples/widgets) |
| 应用自有 Markdown 模型 | [rich-editor](../examples/rich-editor/README.md) |
| 自定义 Widget | [custom-widget](../examples/custom-widget) |
| 大屏组合 | [widgets：图表与监控](../examples/widgets/README.md#图表与监控) |
| 离屏绘制、原生窗口专项 | [render-check](../tools/render-check)、[window-check](../tools/window-check) |

修改框架后的检查入口集中在[内部机制](internals.md#validation)，未完成能力和真实环境验收集中在[路线图](roadmap.md)。
